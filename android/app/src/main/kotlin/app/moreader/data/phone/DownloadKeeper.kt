package app.moreader.data.phone

import androidx.room.withTransaction
import app.moreader.data.api.ApiJson
import app.moreader.data.api.ContributorDto
import app.moreader.data.api.ItemDetailDto
import app.moreader.data.db.DownloadEntity
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.db.PhoneBookEntity
import app.moreader.data.download.DeletedCopies
import app.moreader.data.download.DownloadLayout
import app.moreader.data.download.DownloadManifest
import app.moreader.data.download.ManifestFile
import app.moreader.data.model.ContributorRole
import app.moreader.data.model.ItemKind
import app.moreader.data.model.ReadStatus
import app.moreader.data.sync.OutboxKinds
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.longOrNull
import java.io.File
import java.io.IOException
import java.nio.file.Files

/** Where keeping a download stands between two of its steps (tests stop there, as a killed process would). */
enum class KeepStep {
    /** The files are linked or copied aside; there is no phone book yet. */
    Staged,

    /** The phone book is there, hidden behind the download; what was read and marked is still the server item's. */
    Stored,

    /** The phone book has it all; the download is not removed yet. */
    Migrated,
}

/**
 * The reverse of [PhoneLinker] (ADR 0030): the download of a book the server deleted becomes a book of the phone, with
 * its position, highlights and bookmarks. The download is only read; its owner removes it when [keep] says yes, and
 * until then the phone book is hidden behind it ([PhoneBookEntity.linkedItemId]), so the book is listed once. Each step
 * can be run again.
 *
 * Highlights and bookmarks keep their ids, and the server item's rows stay where they are: a link back recognises them.
 * What waited to be sent for the item is dropped, the server would refuse it. Clippings stay in the server's Journal.
 */
class DownloadKeeper(
    private val books: PhoneBooks,
    private val db: MoreaderDatabase,
    private val serverId: Long,
    private val userId: Long,
    private val usableSpace: (File) -> Long = { it.usableSpace },
    private val clock: () -> Long = System::currentTimeMillis,
    private val hardLink: (from: File, to: File) -> Unit = { from, to -> Files.createLink(to.toPath(), from.toPath()) },
    private val checkpoint: suspend (KeepStep) -> Unit = {},
) : DeletedCopies {
    private val dao = db.phone()
    private val personal = db.personal()

    override suspend fun keptItems(): List<Long> = dao.all().filter { mine(it) }.map { it.originItemId }

    private fun mine(row: PhoneBookEntity) = row.originItemId != 0L && row.ownerServerId == serverId && row.ownerUserId == userId

    override suspend fun keep(
        row: DownloadEntity,
        dir: File,
    ): Boolean {
        val manifest = withContext(Dispatchers.IO) { DownloadManifest.read(dir) } ?: return false
        val phoneId = book(row, manifest, dir) ?: return false
        checkpoint(KeepStep.Stored)
        migrate(row, manifest, phoneId)
        checkpoint(KeepStep.Migrated)
        return true
    }

    /** The phone book of this download, made now unless an earlier run made it; null: there is no room for it. */
    private suspend fun book(
        row: DownloadEntity,
        manifest: DownloadManifest,
        dir: File,
    ): Long? =
        withContext(Dispatchers.IO) {
            val earlier = dao.all().firstOrNull { mine(it) && it.originItemId == row.itemId }
            if (earlier != null && complete(earlier.id)) {
                dao.setOrigin(earlier.id, serverId, userId, row.itemId)
                return@withContext PhoneIds.itemId(earlier.id)
            }
            val staging = File(books.dirOf(PhoneIds.itemId(1)).parentFile, ".keep-$serverId-$userId-${row.itemId}")
            staging.deleteRecursively()
            staging.mkdirs()
            try {
                val files = stage(manifest, dir, staging) ?: return@withContext null
                checkpoint(KeepStep.Staged)
                val fingerprints =
                    files.joinToString("\n") { Fingerprint.of(File(staging, it.name), it.path.substringAfterLast('/')) }
                // The same book was added from this phone before: it is that one.
                val same = dao.all().firstOrNull { fingerprints.isNotEmpty() && it.fingerprints == fingerprints && complete(it.id) }
                if (same != null) {
                    dao.setOrigin(same.id, serverId, userId, row.itemId)
                    return@withContext PhoneIds.itemId(same.id)
                }
                PhoneIds.itemId(store(earlier, row, manifest, files, fingerprints, staging))
            } finally {
                staging.deleteRecursively()
            }
        }

    private fun complete(rowId: Long) = File(books.dirOf(PhoneIds.itemId(rowId)), DownloadLayout.MANIFEST).isFile

    /** The files under the names of a phone book; null when they are not all there or do not fit. */
    private fun stage(
        manifest: DownloadManifest,
        dir: File,
        staging: File,
    ): List<ManifestFile>? {
        val files =
            manifest.files.mapIndexed { index, file ->
                val id = index + 1L
                val path = file.path.substringAfterLast('/')
                val name = DownloadLayout.fileName(id, path)
                if (!place(File(dir, file.name), File(staging, name))) return null
                file.copy(fileId = id, path = path, name = name, etag = "", serverSize = null)
            }
        val pages = manifest.pages.map { DownloadLayout.pageName(it.index) }
        if (pages.any { !place(File(dir, it), File(staging, it)) }) return null
        val cover = File(dir, DownloadLayout.COVER)
        if (cover.isFile && !place(cover, File(staging, DownloadLayout.COVER))) return null
        return files
    }

    private fun place(
        from: File,
        to: File,
    ): Boolean {
        if (!from.isFile) return false
        try {
            hardLink(from, to)
            return true
        } catch (_: IOException) {
            // Android's SELinux rules refuse hard links on many versions.
        } catch (_: UnsupportedOperationException) {
        } catch (_: SecurityException) {
        }
        if (usableSpace(to.parentFile ?: to) < from.length() + PhoneBooks.MIN_FREE_BYTES) return false
        return try {
            from.copyTo(to, overwrite = true)
            true
        } catch (_: IOException) {
            false
        }
    }

    private suspend fun store(
        earlier: PhoneBookEntity?,
        row: DownloadEntity,
        manifest: DownloadManifest,
        files: List<ManifestFile>,
        fingerprints: String,
        staging: File,
    ): Long =
        withContext(NonCancellable) {
            val item = manifest.item
            val kind = ItemKind.entries.firstOrNull { it.wire == row.kind } ?: ItemKind.Unknown
            val author =
                item
                    ?.authors
                    .orEmpty()
                    .filter { it.role == ContributorRole.Author }
                    .joinToString(", ") { it.name }
            // A row without files is what a killed run left: it is filled now.
            val book =
                earlier
                    ?: PhoneBookEntity(
                        kind = row.kind,
                        title = item?.workTitle ?: row.title,
                        author = author,
                        bytes = DownloadLayout.sizeOf(staging),
                        fingerprints = fingerprints,
                        addedAt = clock(),
                        ownerServerId = serverId,
                        ownerUserId = userId,
                        linkedServerId = serverId,
                        linkedItemId = row.itemId,
                        originItemId = row.itemId,
                    ).let { it.copy(id = dao.insert(it)) }
            val phoneId = PhoneIds.itemId(book.id)
            val detail =
                ItemDetailDto(
                    id = phoneId,
                    workId = phoneId,
                    workTitle = book.title,
                    authors = if (author.isEmpty()) emptyList() else listOf(ContributorDto(0, author, ContributorRole.Author)),
                    libraryId = 0,
                    kind = kind,
                    filesCount = maxOf(1, files.size).toLong(),
                    missing = false,
                    durationS = item?.durationS,
                    pages = item?.pages,
                )
            // What the comic reader takes from the work (reading direction); nothing that points at the server.
            val work =
                manifest.work?.copy(id = phoneId, items = emptyList(), coverUrl = null, series = null, libraryIds = emptyList())
            DownloadManifest(
                itemId = phoneId,
                workId = phoneId,
                kind = row.kind,
                item = detail,
                work = work,
                files = files,
                chapters = manifest.chapters,
                pages = manifest.pages,
                savedAt = clock(),
            ).write(staging)
            val target = books.dirOf(phoneId)
            target.deleteRecursively()
            if (!staging.renameTo(target)) throw IOException("Cannot store the book.")
            book.id
        }

    /** Position, marks and "finished" become the phone book's, and what waited to be sent for the item is dropped. */
    private suspend fun migrate(
        row: DownloadEntity,
        manifest: DownloadManifest,
        phoneId: Long,
    ) {
        val fileIds =
            manifest.files.indices.associate { manifest.files[it].fileId to it + 1L }
        db.withTransaction {
            personal.progress(serverId, row.itemId)?.let {
                personal.mergeProgress(
                    it.copy(
                        serverId = PhoneIds.SERVER_ID,
                        itemId = phoneId,
                        locatorJson = withFile(it.locatorJson, fileIds),
                        changedAt = 0,
                        deviceId = null,
                    ),
                )
            }
            val marks = personal.allAnnotations(serverId, row.itemId)
            for (mark in marks) {
                val there = personal.annotation(PhoneIds.SERVER_ID, mark.id)
                if (there != null && there.updatedAt >= mark.updatedAt) continue
                personal.upsertAnnotation(
                    mark.copy(serverId = PhoneIds.SERVER_ID, itemId = phoneId, locatorJson = withFile(mark.locatorJson, fileIds)),
                )
            }
            if (personal.readsOf(serverId, row.workId).firstOrNull()?.status == ReadStatus.Finished.wire) {
                val rowId = PhoneIds.rowId(phoneId)
                if (dao.get(rowId)?.finished == false) dao.setFinished(rowId, true, clock())
            }
            dropWaiting(row.itemId, marks.mapTo(HashSet()) { it.id })
        }
    }

    private suspend fun dropWaiting(
        itemId: Long,
        markIds: Set<String>,
    ) {
        val outbox = db.outbox()
        for (op in outbox.all(serverId, userId)) {
            val payload = runCatching { ApiJson.parseToJsonElement(op.payloadJson) as? JsonObject }.getOrNull() ?: continue

            fun item() = (payload["item_id"] as? JsonPrimitive)?.longOrNull

            fun mark() = (payload["id"] as? JsonPrimitive)?.contentOrNull
            val dead =
                when (op.kind) {
                    OutboxKinds.PROGRESS_PUT, OutboxKinds.BOOKMARK_CREATE, OutboxKinds.ANNOTATION_CREATE -> item() == itemId

                    OutboxKinds.BOOKMARK_UPDATE, OutboxKinds.BOOKMARK_DELETE,
                    OutboxKinds.ANNOTATION_UPDATE, OutboxKinds.ANNOTATION_DELETE,
                    -> mark() in markIds

                    else -> false
                }
            if (dead) outbox.delete(op.id)
        }
    }

    private fun withFile(
        locatorJson: String,
        fileIds: Map<Long, Long>,
    ): String {
        val locator = runCatching { ApiJson.parseToJsonElement(locatorJson) as? JsonObject }.getOrNull() ?: return locatorJson
        val file = (locator["file_id"] as? JsonPrimitive)?.longOrNull?.let(fileIds::get) ?: return locatorJson
        return JsonObject(locator + ("file_id" to JsonPrimitive(file))).toString()
    }
}
