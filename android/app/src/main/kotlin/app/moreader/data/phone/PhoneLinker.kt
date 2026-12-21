package app.moreader.data.phone

import app.moreader.audio.AudiobookLoader
import app.moreader.data.api.ApiException
import app.moreader.data.api.ApiJson
import app.moreader.data.api.FileDto
import app.moreader.data.api.FingerprintMatchDto
import app.moreader.data.api.MoreaderApi
import app.moreader.data.api.ProgressInfoDto
import app.moreader.data.db.AnnotationEntity
import app.moreader.data.db.PersonalDao
import app.moreader.data.db.PhoneBookEntity
import app.moreader.data.download.DownloadLayout
import app.moreader.data.download.DownloadManager
import app.moreader.data.download.DownloadManifest
import app.moreader.data.download.DownloadState
import app.moreader.data.download.FileFetcher
import app.moreader.data.download.ManifestFile
import app.moreader.data.model.ItemKind
import app.moreader.data.sync.AnnotationCreateOp
import app.moreader.data.sync.BookmarkCreateOp
import app.moreader.data.sync.BookmarkUpdateOp
import app.moreader.data.sync.OutboxKinds
import app.moreader.data.sync.ProgressPutOp
import app.moreader.data.sync.SyncWriter
import app.moreader.data.sync.toDto
import app.moreader.data.sync.toEntity
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.intOrNull
import kotlinx.serialization.json.longOrNull
import java.io.File
import java.io.IOException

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

    data object Failed : LinkResult
}

/**
 * Links a book from the phone to the server's copy of it (ADR 0024): when the server has a file with the same content
 * fingerprint (every file, for an audiobook of several), the phone copy becomes that item's download, and what was read
 * and marked here goes to the server item through the outbox. Only the fingerprints are sent, and only when the user
 * asks or lets new books be checked.
 */
class PhoneLinker(
    private val api: MoreaderApi,
    private val books: PhoneBooks,
    private val downloads: DownloadManager,
    private val personal: PersonalDao,
    private val writer: SyncWriter,
    private val fetcher: FileFetcher,
    private val scratch: File,
    private val isOpen: (Long) -> Boolean = { false },
    private val onUnauthorized: () -> Unit = {},
) {
    private val lock = Mutex()

    private class Opened : Exception()

    /** Looks up the books still waiting for it. Stops at the first sign that the server is not there. */
    suspend fun checkPending() {
        for (row in books.all().filter { it.checkServer }) {
            val result = link(PhoneIds.itemId(row.id))
            if (result == LinkResult.Offline) return
        }
    }

    suspend fun link(itemId: Long): LinkResult =
        lock.withLock {
            val row = books.get(itemId) ?: return@withLock LinkResult.Failed
            if (isOpen(itemId)) return@withLock LinkResult.Busy
            try {
                attempt(itemId, row).also { result ->
                    // Answered: not asked again on its own.
                    if (result == LinkResult.NotFound || result == LinkResult.Different) books.setCheckServer(itemId, false)
                }
            } catch (e: CancellationException) {
                throw e
            } catch (_: Opened) {
                LinkResult.Busy
            } catch (e: ApiException) {
                if (e.isUnauthorized) onUnauthorized()
                if (e.status >= 500 || e.isUnauthorized) LinkResult.Offline else LinkResult.Failed
            } catch (e: IOException) {
                LinkResult.Offline
            }
        }

    private suspend fun attempt(
        itemId: Long,
        row: PhoneBookEntity,
    ): LinkResult {
        val matches = row.fingerprints.lines().map { api.itemByFingerprint(it) ?: return LinkResult.NotFound }
        val item = matches.first().item
        if (matches.any { it.item.id != item.id } || item.kind.wire != row.kind) return LinkResult.Different
        val local = books.manifest(itemId) ?: return LinkResult.Failed
        val listed = api.itemFiles(item.id).filter { !it.missing }
        val already = downloads.row(item.id)?.state == DownloadState.COMPLETE && downloads.directory(item.id) != null
        if (already) {
            // Downloaded on its own meanwhile (or a link that was cut short after the move): only what was read moves.
            val download = downloads.manifest(item.id) ?: return LinkResult.Failed
            migrate(itemId, item.id, fileIds(local, matches, download.files.map { it.fileId }))
        } else if (item.kind == ItemKind.Comic) {
            val pages = api.pages(item.id).pages
            if (pages.size != local.pages.size || listed.size != 1) return LinkResult.Different
            val sources = local.pages.indices.map { File(books.dirOf(itemId), DownloadLayout.pageName(it)) to DownloadLayout.pageName(it) }
            if (!adopt(itemId, row, item.id, matches, emptyList(), sources, pages)) return LinkResult.Failed
            migrate(itemId, item.id, emptyMap())
        } else {
            // What a download of this item holds: every track of an audiobook, the one file of a book.
            val wanted =
                if (item.kind == ItemKind.Audio) {
                    AudiobookLoader.sortTracks(listed)
                } else {
                    listed.filter { it.id == matches.first().fileId }
                }
            if (wanted.map { it.id }.sorted() != matches.map { it.fileId }.sorted() || local.files.size != matches.size) {
                return LinkResult.Different
            }
            val byServerId = matches.indices.associate { matches[it].fileId to local.files[it] }
            val files = wanted.map { it.asManifest(byServerId.getValue(it.id)) }
            val sources = wanted.zip(files).map { (server, file) ->
                File(books.dirOf(itemId), byServerId.getValue(server.id).name) to
                    file.name
            }
            if (!adopt(itemId, row, item.id, matches, files, sources, emptyList())) return LinkResult.Failed
            migrate(itemId, item.id, fileIds(local, matches, emptyList()))
        }
        books.erase(itemId)
        return LinkResult.Linked(item.workTitle, item.id)
    }

    /** Which server file each phone file is (the id an audio position or bookmark names). */
    private fun fileIds(
        local: DownloadManifest,
        matches: List<FingerprintMatchDto>,
        downloaded: List<Long>,
    ): Map<Long, Long> =
        local.files.indices
            .filter { it < matches.size && (downloaded.isEmpty() || matches[it].fileId in downloaded) }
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
        itemId: Long,
        matches: List<FingerprintMatchDto>,
        files: List<ManifestFile>,
        sources: List<Pair<File, String>>,
        pages: List<app.moreader.data.api.PageInfoDto>,
    ): Boolean {
        val item = matches.first().item
        // All that needs the server comes first: the move is then only on this device.
        val work = optional { api.work(item.workId) }
        val chapters = if (item.kind == ItemKind.Audio) optional { api.chapters(itemId) }.orEmpty() else emptyList()
        val cover =
            item.coverUrl?.let { url ->
                optional {
                    scratch.mkdirs()
                    val file = File(scratch, "cover-$itemId").also { it.delete() }
                    fetcher.fetch(api.resolve(url, mapOf("size" to "full")), file, 0)
                    File(file.path + ".etag").delete()
                    file
                }
            } ?: books.coverFile(phoneId)
        val manifest =
            DownloadManifest(
                itemId = itemId,
                workId = item.workId,
                kind = row.kind,
                item = item,
                work = work,
                files = files,
                chapters = chapters,
                pages = pages,
                savedAt = System.currentTimeMillis(),
            )
        // Opened while the server was being asked: not moved under the reader, asked again later.
        if (isOpen(phoneId)) throw Opened()
        return downloads.adopt(manifest, sources, item.workTitle, work?.subtitle, item.coverUrl, cover)
    }

    private suspend fun <T> optional(block: suspend () -> T): T? =
        try {
            block()
        } catch (e: CancellationException) {
            throw e
        } catch (_: Exception) {
            null
        }

    /** The position, highlights and bookmarks of the phone book become the server item's, and go to the server. */
    private suspend fun migrate(
        phoneId: Long,
        itemId: Long,
        fileIds: Map<Long, Long>,
    ) = withContext(NonCancellable + Dispatchers.IO) {
        val serverId = writer.serverId
        personal.progress(PhoneIds.SERVER_ID, phoneId)?.toDto()?.let { local ->
            val locator = withServerFile(local.locator, fileIds)
            val moved =
                ProgressInfoDto(
                    itemId,
                    locator,
                    local.percent,
                    local.updatedAt,
                    changedAt = 0,
                    deviceId = null,
                    positionS = local.positionS,
                )
            // Only if the server item has nothing newer here; the server decides the same way (409).
            if (personal.mergeProgress(moved.toEntity(serverId))) {
                writer.queue(
                    OutboxKinds.PROGRESS_PUT,
                    ProgressPutOp.serializer(),
                    ProgressPutOp(itemId, locator, local.percent, local.updatedAt, local.positionS),
                    dedupeKey = "progress:$itemId",
                )
            }
        }
        for (mark in personal.annotations(PhoneIds.SERVER_ID, phoneId)) send(mark, itemId, fileIds)
    }

    private suspend fun send(
        mark: AnnotationEntity,
        itemId: Long,
        fileIds: Map<Long, Long>,
    ) {
        val parsed = runCatching { ApiJson.parseToJsonElement(mark.locatorJson) as? JsonObject }.getOrNull() ?: return
        val locator = withServerFile(parsed, fileIds)
        // The same id under the server's book: the row moves (ids are UUIDs, the phone book's rows are deleted by item).
        personal.upsertAnnotation(mark.copy(serverId = writer.serverId, itemId = itemId, locatorJson = locator.toString()))
        val page = mark.page
        if (page != null) {
            val pages = (locator["pages"] as? JsonPrimitive)?.intOrNull ?: page
            writer.queue(OutboxKinds.BOOKMARK_CREATE, BookmarkCreateOp.serializer(), BookmarkCreateOp(itemId, mark.id, page, pages))
            mark.note?.let { note ->
                writer.queue(
                    OutboxKinds.BOOKMARK_UPDATE,
                    BookmarkUpdateOp.serializer(),
                    BookmarkUpdateOp(mark.id, JsonObject(mapOf("note" to JsonPrimitive(note)))),
                )
            }
        } else {
            writer.queue(
                OutboxKinds.ANNOTATION_CREATE,
                AnnotationCreateOp.serializer(),
                AnnotationCreateOp(itemId, mark.id, mark.kind, locator, mark.color, mark.note),
            )
        }
    }

    private fun withServerFile(
        locator: JsonObject,
        fileIds: Map<Long, Long>,
    ): JsonObject {
        val server = (locator["file_id"] as? JsonPrimitive)?.longOrNull?.let(fileIds::get) ?: return locator
        return JsonObject(locator + ("file_id" to JsonPrimitive(server)))
    }
}
