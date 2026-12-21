package app.moreader.data.phone

import androidx.room.withTransaction
import app.moreader.audio.AudiobookLoader
import app.moreader.data.api.ApiException
import app.moreader.data.api.ApiJson
import app.moreader.data.api.FileDto
import app.moreader.data.api.FingerprintMatchDto
import app.moreader.data.api.ItemDetailDto
import app.moreader.data.api.MoreaderApi
import app.moreader.data.api.PageInfoDto
import app.moreader.data.api.ProgressInfoDto
import app.moreader.data.db.AnnotationEntity
import app.moreader.data.db.ClippingEntity
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.db.PhoneBookEntity
import app.moreader.data.db.ReadEntity
import app.moreader.data.download.AdoptResult
import app.moreader.data.download.DownloadLayout
import app.moreader.data.download.DownloadManager
import app.moreader.data.download.DownloadManifest
import app.moreader.data.download.DownloadState
import app.moreader.data.download.FileFetcher
import app.moreader.data.download.ManifestFile
import app.moreader.data.model.ClippingKind
import app.moreader.data.model.ItemKind
import app.moreader.data.model.ReadFormat
import app.moreader.data.model.ReadStatus
import app.moreader.data.sync.AnnotationCreateOp
import app.moreader.data.sync.AnnotationUpdateOp
import app.moreader.data.sync.BookmarkCreateOp
import app.moreader.data.sync.BookmarkUpdateOp
import app.moreader.data.sync.ClippingCreateOp
import app.moreader.data.sync.ClippingIdOp
import app.moreader.data.sync.ClippingUpdateOp
import app.moreader.data.sync.OutboxKinds
import app.moreader.data.sync.ProgressPutOp
import app.moreader.data.sync.ReadCreateOp
import app.moreader.data.sync.SyncWriter
import app.moreader.data.sync.rectDto
import app.moreader.data.sync.toDto
import app.moreader.data.sync.toEntity
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.intOrNull
import kotlinx.serialization.json.longOrNull
import kotlinx.serialization.json.put
import java.io.File
import java.io.IOException
import java.time.Instant
import java.time.ZoneOffset
import java.util.UUID

/** What looking a phone book up on the server led to. */
sealed interface LinkResult {
    /** It is the server's book now: its download, with this item id. */
    data class Linked(
        val title: String,
        val itemId: Long,
    ) : LinkResult

    /** The server has no file with this content (that this account may see). */
    data object NotFound : LinkResult

    /** The server has the file, but its book is made of other files: the phone copy stays as it is. */
    data object Different : LinkResult

    /** The server could not be reached. */
    data object Offline : LinkResult

    /** It is open in a reader or the player: not moved under it. */
    data object Busy : LinkResult

    /** The device has no room to make the download. */
    data object NoSpace : LinkResult

    data object Failed : LinkResult
}

/** Where a link stands between two of its steps (tests stop there, as a killed process would). */
enum class LinkStep {
    /** The download is complete; what was read and marked is still only the phone book's. */
    Downloaded,

    /** The server item has it all; the phone book is not erased yet. */
    Migrated,
}

/**
 * Links a book from the phone to the server's copy of it (ADR 0024): when the server has a file with the same content
 * fingerprint (every file, for an audiobook of several), the phone copy becomes that item's download, and what was read
 * and marked here goes to the server item through the outbox. Only the fingerprints are sent, and only when the user
 * asks or lets new books be checked.
 *
 * Nothing of the phone book is given up before the server item has it: the download is made of links or copies and
 * completed, then the position and marks are copied over, and only then the phone book is erased. Each step can be run
 * again, so a link that is cut short anywhere is finished by the next one.
 */
class PhoneLinker(
    private val api: MoreaderApi,
    private val books: PhoneBooks,
    private val downloads: DownloadManager,
    private val db: MoreaderDatabase,
    private val writer: SyncWriter,
    private val fetcher: FileFetcher,
    private val scratch: File,
    private val isOpen: (Long) -> Boolean = { false },
    private val onUnauthorized: () -> Unit = {},
    /** Whether the login this linker was made for is still the current one. */
    private val stillSignedIn: () -> Boolean = { true },
    private val checkpoint: suspend (LinkStep) -> Unit = {},
) {
    private val lock = Mutex()
    private val personal = db.personal()
    private val owner = PhoneOwner(writer.serverId, writer.userId)

    /**
     * Looks up the books this account added that still wait for it, while [enabled] (the setting). Stops at the first
     * sign that the server is not there.
     */
    suspend fun checkPending(enabled: suspend () -> Boolean = { true }) {
        for (row in books.all()) {
            if (!enabled() || !stillSignedIn()) return
            if (checkNew(PhoneIds.itemId(row.id)) == LinkResult.Offline) return
        }
    }

    /**
     * The check nobody tapped for: only a book that waits for it, and only for the server and user who added it. Null
     * when it is not this account's to check.
     */
    suspend fun checkNew(itemId: Long): LinkResult? {
        val row = books.get(itemId) ?: return null
        if (!row.checkServer || row.owner != owner || !stillSignedIn()) return null
        return link(itemId)
    }

    /** "Look for this book on my server": asked by whoever is signed in. */
    suspend fun link(itemId: Long): LinkResult =
        lock.withLock {
            val row = books.get(itemId) ?: return@withLock LinkResult.Failed
            if (isOpen(itemId)) return@withLock LinkResult.Busy
            if (!stillSignedIn()) return@withLock LinkResult.Failed
            try {
                attempt(itemId, row).also { result ->
                    // Answered: the account whose check this is does not ask again on its own.
                    val answered = result == LinkResult.NotFound || result == LinkResult.Different
                    if (answered && row.owner == owner) books.setCheckServer(itemId, false)
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: ApiException) {
                if (e.isUnauthorized) onUnauthorized()
                if (e.status >= 500 || e.isUnauthorized) LinkResult.Offline else LinkResult.Failed
            } catch (e: IOException) {
                LinkResult.Offline
            }
        }

    /** What a download of the item holds, which the phone book must be exactly. */
    private class Wanted(
        val files: List<FileDto>,
        val pages: List<PageInfoDto>,
    )

    private suspend fun wanted(
        item: ItemDetailDto,
        local: DownloadManifest,
        matches: List<FingerprintMatchDto>,
    ): Wanted? {
        val listed = api.itemFiles(item.id).filter { !it.missing }
        if (item.kind == ItemKind.Comic) {
            val pages = api.pages(item.id).pages
            val same = pages.size == local.pages.size && listed.map { it.id } == matches.map { it.fileId }
            return if (same) Wanted(emptyList(), pages) else null
        }
        // Every track of an audiobook, the one file of a book.
        val files =
            if (item.kind == ItemKind.Audio) AudiobookLoader.sortTracks(listed) else listed.filter { it.id == matches.first().fileId }
        val same = local.files.size == matches.size && files.map { it.id }.sorted() == matches.map { it.fileId }.sorted()
        return if (same) Wanted(files, emptyList()) else null
    }

    private suspend fun attempt(
        itemId: Long,
        row: PhoneBookEntity,
    ): LinkResult {
        val matches = row.fingerprints.lines().map { api.itemByFingerprint(it) ?: return LinkResult.NotFound }
        val item = matches.first().item
        if (matches.any { it.item.id != item.id } || item.kind.wire != row.kind) return LinkResult.Different
        val local = books.manifest(itemId) ?: return LinkResult.Failed
        val wanted = wanted(item, local, matches) ?: return LinkResult.Different
        // Asked now, while nothing has moved: a finished book keeps that, unless the server knows it already.
        val finishedThere = row.finished && api.workReads(item.workId).any { it.status == ReadStatus.Finished }

        val there = downloads.row(item.id)?.state == DownloadState.COMPLETE && downloads.directory(item.id) != null
        if (there) {
            // Downloaded on its own, or by a link that was cut short: it must hold the same files.
            val download = downloads.manifest(item.id) ?: return LinkResult.Failed
            val same =
                if (item.kind == ItemKind.Comic) {
                    download.pages.size == wanted.pages.size
                } else {
                    download.files.map { it.fileId }.sorted() == wanted.files.map { it.id }.sorted()
                }
            if (!same) return LinkResult.Different
        } else {
            if (isOpen(item.id)) return LinkResult.Busy
            val adopted = adopt(itemId, row, item, matches, wanted, local)
            if (adopted != AdoptResult.Adopted) return if (adopted == AdoptResult.NoSpace) LinkResult.NoSpace else LinkResult.Failed
        }
        // From here on the server's book is the one on show; this one waits to be erased.
        books.setLinked(itemId, writer.serverId, item.id)
        checkpoint(LinkStep.Downloaded)

        // Opened while the server was being asked: not moved under the reader, finished by the next try.
        if (isOpen(itemId)) return LinkResult.Busy
        if (!stillSignedIn()) return LinkResult.Failed
        migrate(itemId, row, item, fileIds(local, matches), finishedThere)
        checkpoint(LinkStep.Migrated)

        if (isOpen(itemId)) return LinkResult.Busy
        books.erase(itemId)
        return LinkResult.Linked(item.workTitle, item.id)
    }

    /** Which server file each phone file is (the id an audio position or bookmark names). */
    private fun fileIds(
        local: DownloadManifest,
        matches: List<FingerprintMatchDto>,
    ): Map<Long, Long> = local.files.indices
        .filter { it < matches.size }
        .associate { local.files[it].fileId to matches[it].fileId }

    private fun FileDto.asManifest(local: ManifestFile) =
        ManifestFile(
            fileId = id,
            path = path,
            name = DownloadLayout.fileName(id, path),
            size = local.size,
            contentType = contentType,
            durationS = durationS,
            trackNo = trackNo,
            serverSize = size.takeIf { it != local.size },
        )

    private suspend fun adopt(
        phoneId: Long,
        row: PhoneBookEntity,
        item: ItemDetailDto,
        matches: List<FingerprintMatchDto>,
        wanted: Wanted,
        local: DownloadManifest,
    ): AdoptResult {
        val dir = books.dirOf(phoneId)
        val localByServerId = if (wanted.files.isEmpty()) {
            emptyMap()
        } else {
            matches.indices.associate {
                matches[it].fileId to local.files[it]
            }
        }
        val files = wanted.files.map { it.asManifest(localByServerId.getValue(it.id)) }
        val sources =
            if (item.kind == ItemKind.Comic) {
                local.pages.indices.map { File(dir, DownloadLayout.pageName(it)) to DownloadLayout.pageName(it) }
            } else {
                wanted.files.zip(files).map { (server, file) -> File(dir, localByServerId.getValue(server.id).name) to file.name }
            }
        // All that needs the server comes first: what follows is only on this device.
        val work = optional { api.work(item.workId) }
        val chapters = if (item.kind == ItemKind.Audio) optional { api.chapters(item.id) }.orEmpty() else emptyList()
        val fetched =
            item.coverUrl?.let { url ->
                optional {
                    scratch.mkdirs()
                    val file = File(scratch, "cover-${item.id}").also { it.delete() }
                    fetcher.fetch(api.resolve(url, mapOf("size" to "full")), file, 0)
                    File(file.path + ".etag").delete()
                    file
                }
            }
        val manifest =
            DownloadManifest(
                itemId = item.id,
                workId = item.workId,
                kind = row.kind,
                item = item,
                work = work,
                files = files,
                chapters = chapters,
                pages = wanted.pages,
                savedAt = System.currentTimeMillis(),
            )
        return try {
            downloads.adopt(manifest, sources, item.workTitle, work?.subtitle, item.coverUrl, fetched ?: books.coverFile(phoneId))
        } finally {
            fetched?.delete()
        }
    }

    private suspend fun <T> optional(block: suspend () -> T): T? =
        try {
            block()
        } catch (e: CancellationException) {
            throw e
        } catch (_: Exception) {
            null
        }

    /**
     * Copies the position, highlights, bookmarks, clippings and "finished" of the phone book to the server item and queues them, in
     * one transaction. The phone book's own rows stay until it is erased. Running it again changes nothing that was
     * copied before, except for a mark edited on the phone book after the server item's copy.
     */
    private suspend fun migrate(
        phoneId: Long,
        row: PhoneBookEntity,
        item: ItemDetailDto,
        fileIds: Map<Long, Long>,
        finishedThere: Boolean,
    ) {
        db.withTransaction {
            migrateProgress(phoneId, item.id, fileIds)
            for (mark in personal.annotations(PhoneIds.SERVER_ID, phoneId)) migrateMark(mark, item.id, fileIds)
            for (clipping in db.journal().clippingsOfItem(PhoneIds.SERVER_ID, phoneId)) migrateClipping(clipping, item)
            if (row.finished && !finishedThere) migrateFinished(row, item)
        }
        writer.wake()
    }

    private suspend fun migrateProgress(
        phoneId: Long,
        itemId: Long,
        fileIds: Map<Long, Long>,
    ) {
        val local = personal.progress(PhoneIds.SERVER_ID, phoneId)?.toDto() ?: return
        val locator = withServerFile(local.locator, fileIds)
        val moved =
            ProgressInfoDto(itemId, locator, local.percent, local.updatedAt, changedAt = 0, deviceId = null, positionS = local.positionS)
        // Only if the server item has nothing newer here; the server decides the same way (409).
        if (!personal.mergeProgress(moved.toEntity(writer.serverId))) return
        writer.queue(
            OutboxKinds.PROGRESS_PUT,
            ProgressPutOp.serializer(),
            ProgressPutOp(itemId, locator, local.percent, local.updatedAt, local.positionS),
            dedupeKey = "progress:$itemId",
        )
    }

    /** The id a phone mark has once it is the server item's: the same on every run. */
    private fun markId(phoneMarkId: String): String =
        UUID.nameUUIDFromBytes("phone:${owner.serverId}:${owner.userId}:$phoneMarkId".toByteArray()).toString()

    /**
     * A clipping of the phone book becomes the server item's, with an id of its own (the same on every run), filed under
     * the server's work, and goes out through the outbox like one made there. A quote taken from a highlight points at
     * that highlight's new id.
     */
    private suspend fun migrateClipping(
        clipping: ClippingEntity,
        item: ItemDetailDto,
    ) {
        val journal = db.journal()
        val id = UUID.nameUUIDFromBytes("phone:${owner.serverId}:${owner.userId}:clipping:${clipping.id}".toByteArray()).toString()
        val there = journal.clipping(writer.serverId, id)
        if (there != null) {
            // Copied before: what was written since (the note) or removed on the phone book follows.
            if (clipping.updatedAt > there.updatedAt && !there.deleted && (clipping.deleted || clipping.note != there.note)) {
                journal.upsertClipping(there.copy(note = clipping.note, deleted = clipping.deleted, updatedAt = clipping.updatedAt))
                if (clipping.deleted) {
                    writer.queue(OutboxKinds.CLIPPING_DELETE, ClippingIdOp.serializer(), ClippingIdOp(id))
                } else {
                    val fields = buildJsonObject { put("note", clipping.note) }
                    writer.queue(OutboxKinds.CLIPPING_UPDATE, ClippingUpdateOp.serializer(), ClippingUpdateOp(id, fields))
                }
            }
            return
        }
        if (clipping.deleted) return
        val highlight = clipping.sourceHighlightId?.let(::markId)
        val moved =
            clipping.copy(
                serverId = writer.serverId,
                id = id,
                workId = item.workId,
                itemId = item.id,
                sourceHighlightId = highlight,
            )
        journal.upsertClipping(moved)
        val locator = clipping.locatorJson?.let { runCatching { ApiJson.parseToJsonElement(it) as? JsonObject }.getOrNull() }
        val rect = moved.rectDto()
        writer.queue(
            OutboxKinds.CLIPPING_CREATE,
            ClippingCreateOp.serializer(),
            ClippingCreateOp(
                itemId = item.id,
                id = id,
                kind = ClippingKind.entries.firstOrNull { it.wire == clipping.kind } ?: return,
                note = clipping.note,
                locator = locator,
                pageIndex = clipping.pageIndex,
                rect = rect,
                positionS = clipping.positionS,
                spanS = clipping.spanS,
                sourceHighlightId = highlight,
            ),
        )
    }

    private suspend fun migrateMark(
        mark: AnnotationEntity,
        itemId: Long,
        fileIds: Map<Long, Long>,
    ) {
        val parsed = runCatching { ApiJson.parseToJsonElement(mark.locatorJson) as? JsonObject }.getOrNull() ?: return
        // An id of its own, the same on every run: the phone's row and the server item's never stand for each other.
        val id = markId(mark.id)
        val there = personal.annotation(writer.serverId, id)
        if (there != null) {
            if (!there.deleted && mark.updatedAt > there.updatedAt) updateMark(there, mark)
            return
        }
        val locator = withServerFile(parsed, fileIds)
        personal.upsertAnnotation(mark.copy(serverId = writer.serverId, id = id, itemId = itemId, locatorJson = locator.toString()))
        val page = mark.page
        if (page != null) {
            val pages = (locator["pages"] as? JsonPrimitive)?.intOrNull ?: page
            writer.queue(OutboxKinds.BOOKMARK_CREATE, BookmarkCreateOp.serializer(), BookmarkCreateOp(itemId, id, page, pages))
            mark.note?.let { note ->
                writer.queue(
                    OutboxKinds.BOOKMARK_UPDATE,
                    BookmarkUpdateOp.serializer(),
                    BookmarkUpdateOp(id, buildJsonObject { put("note", note) }),
                )
            }
        } else {
            writer.queue(
                OutboxKinds.ANNOTATION_CREATE,
                AnnotationCreateOp.serializer(),
                AnnotationCreateOp(itemId, id, mark.kind, locator, mark.color, mark.note),
            )
        }
    }

    /** The phone book's mark was changed after it was copied: the later text wins, as everywhere. */
    private suspend fun updateMark(
        there: AnnotationEntity,
        mark: AnnotationEntity,
    ) {
        if (there.note == mark.note && there.color == mark.color) return
        personal.upsertAnnotation(there.copy(note = mark.note, color = mark.color, updatedAt = mark.updatedAt))
        val fields =
            buildJsonObject {
                put("note", mark.note)
                if (there.page == null) mark.color?.let { put("color", it) }
            }
        if (there.page != null) {
            writer.queue(OutboxKinds.BOOKMARK_UPDATE, BookmarkUpdateOp.serializer(), BookmarkUpdateOp(there.id, fields))
        } else {
            writer.queue(OutboxKinds.ANNOTATION_UPDATE, AnnotationUpdateOp.serializer(), AnnotationUpdateOp(there.id, fields))
        }
    }

    /** A finished read of the work with the day it was marked, unless one is already there. */
    private suspend fun migrateFinished(
        row: PhoneBookEntity,
        item: ItemDetailDto,
    ) {
        if (personal.readsOf(writer.serverId, item.workId).any { it.status == ReadStatus.Finished.wire }) return
        val at = if (row.finishedAt > 0) row.finishedAt else System.currentTimeMillis()
        val day = Instant
            .ofEpochMilli(at)
            .atZone(ZoneOffset.UTC)
            .toLocalDate()
            .toString()
        val format = if (item.kind == ItemKind.Audio) ReadFormat.Audiobook else ReadFormat.Ebook
        // A temporary (negative) id until the server answers, as for a read typed offline.
        val id = minOf(-1L, (personal.minReadId(writer.serverId) ?: 0L) - 1)
        val seconds = at / 1000
        personal.upsertRead(
            ReadEntity(
                writer.serverId,
                id,
                item.workId,
                ReadStatus.Finished.wire,
                null,
                day,
                format.wire,
                seconds,
                seconds,
                deleted = false,
            ),
        )
        writer.queue(
            OutboxKinds.READ_CREATE,
            ReadCreateOp.serializer(),
            ReadCreateOp(id, item.workId, ReadStatus.Finished, finishedOn = day, formatHint = format),
        )
    }

    private fun withServerFile(
        locator: JsonObject,
        fileIds: Map<Long, Long>,
    ): JsonObject {
        val server = (locator["file_id"] as? JsonPrimitive)?.longOrNull?.let(fileIds::get) ?: return locator
        return JsonObject(locator + ("file_id" to JsonPrimitive(server)))
    }
}
