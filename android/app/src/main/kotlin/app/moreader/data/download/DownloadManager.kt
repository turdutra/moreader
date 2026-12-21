package app.moreader.data.download

import app.moreader.data.api.ApiException
import app.moreader.data.api.FileDto
import app.moreader.data.api.MoreaderApi
import app.moreader.data.api.serverErrorRes
import app.moreader.data.db.DownloadEntity
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.model.ItemKind
import app.moreader.data.net.NetworkPolicy
import app.moreader.data.repo.toBookFormat
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.isActive
import kotlinx.coroutines.withContext
import java.io.File
import java.io.IOException

object DownloadState {
    const val QUEUED = "queued"
    const val RUNNING = "running"
    const val COMPLETE = "complete"
    const val FAILED = "failed"

    /** In a queued row's `error`: it waits because "Wi-Fi only" does not allow the network. */
    const val WAITING_FOR_WIFI = "waiting-for-wifi"
}

/** Starts and stops the background jobs (WorkManager in the app, a fake in tests). */
interface DownloadScheduler {
    fun schedule(
        serverId: Long,
        userId: Long,
        itemId: Long,
        /** The user just asked for this one: start at once. */
        expedited: Boolean = false,
    )

    /** Whether a job that will run is there for the item (after an update or a failure there may be none). */
    suspend fun isScheduled(
        serverId: Long,
        userId: Long,
        itemId: Long,
    ): Boolean = true

    fun cancel(
        serverId: Long,
        userId: Long,
        itemId: Long,
    )

    fun cancelAll()
}

/** An item the user asked to keep, with what it will cost. */
data class PlannedItem(
    val itemId: Long,
    val workId: Long,
    val kind: ItemKind,
    val title: String,
    val subtitle: String?,
    val coverPath: String?,
    /** Bytes the item's files hold on the server (a comic's pages are fetched at a chosen width: about this much or less). */
    val bytes: Long,
)

data class DownloadPlan(
    val items: List<PlannedItem>,
    /** Items of the request that are already downloaded or on their way. */
    val alreadyThere: Int = 0,
) {
    val totalBytes: Long get() = items.sumOf { it.bytes }
}

sealed interface EnqueueResult {
    data class Queued(
        val count: Int,
    ) : EnqueueResult

    data object NothingToDo : EnqueueResult

    /** It would pass the storage limit the user set. */
    data class OverLimit(
        val needed: Long,
        val limit: Long,
        val used: Long,
    ) : EnqueueResult

    /** The device does not have the room. */
    data class NoSpace(
        val needed: Long,
        val free: Long,
    ) : EnqueueResult
}

sealed interface RunResult {
    data object Complete : RunResult

    /** Try again later (no network, a 5xx): what was fetched stays. */
    data class Retry(
        val reason: String,
    ) : RunResult

    /** Cannot work (no file on the server, no room): shown to the user. */
    data class Failed(
        val reason: String,
    ) : RunResult

    /** The server no longer lets this user have the item: the download is removed. */
    data object AccessLost : RunResult

    /** Deleted while it ran, or never there. */
    data object Gone : RunResult
}

/** A downloaded ebook file. */
data class LocalBookFile(
    val file: File,
    val sourceName: String,
)

/** What the readers ask of the downloads: is this item on the device, complete, and where. */
interface LocalDownloads {
    suspend fun bookFile(itemId: Long): LocalBookFile?

    suspend fun manifest(itemId: Long): DownloadManifest?

    /** The directory of a complete download (its files and pages), or null. */
    suspend fun directory(itemId: Long): File?
}

/**
 * Downloads for offline use of one account (ADR 0015). Items are fetched into
 * `filesDir/downloads/<server>/<user>/<item>/` by background jobs (the [DownloadScheduler]) that call [run]; the
 * manager keeps the bookkeeping in Room and answers the readers ([LocalDownloads]).
 *
 * Storage limit and free space are checked before anything is queued; a file is checked against the size the server
 * listed when it finishes and against its ETag later ([checkForUpdates]); a download whose item the server no longer
 * shows to this user (404 or 403) is removed ([verifyAccess], [run]).
 */
class DownloadManager(
    private val filesDir: File,
    db: MoreaderDatabase,
    private val api: MoreaderApi,
    private val fetcher: FileFetcher,
    private val serverId: Long,
    private val userId: Long,
    private val scheduler: DownloadScheduler,
    private val settings: suspend () -> DownloadSettings,
    private val onUnauthorized: () -> Unit = {},
    private val usableSpace: (File) -> Long = { it.usableSpace },
    private val clock: () -> Long = System::currentTimeMillis,
) : LocalDownloads {
    private val dao = db.downloads()

    private fun dirOf(itemId: Long) = DownloadLayout.itemDir(filesDir, serverId, userId, itemId)

    fun observeAll(): Flow<List<DownloadEntity>> = dao.observeAll(serverId, userId)

    fun observe(itemId: Long): Flow<DownloadEntity?> = dao.observe(serverId, userId, itemId)

    suspend fun usedBytes(): Long = dao.usedBytes(serverId, userId)

    suspend fun titleOf(itemId: Long): String? = dao.get(serverId, userId, itemId)?.title

    suspend fun row(itemId: Long): DownloadEntity? = dao.get(serverId, userId, itemId)

    // ---- planning and queueing ----

    /**
     * What downloading [workIds] would take. Per work the readable items (comic, EPUB, PDF, MOBI/AZW3, FB2) are
     * taken, or the audiobook when there is no readable one; with [onlyItem] exactly that item. Files that are
     * already downloaded or queued are left out and counted in [DownloadPlan.alreadyThere].
     * @throws IOException @throws ApiException
     */
    suspend fun plan(
        workIds: List<Long>,
        onlyItem: Long? = null,
    ): DownloadPlan {
        val items = mutableListOf<PlannedItem>()
        var already = 0
        for (workId in workIds.distinct()) {
            val work = api.work(workId)
            val candidates = work.items.filter {
                !it.missing &&
                    (it.kind == ItemKind.Audio || it.kind == ItemKind.Comic || it.kind.toBookFormat() != null)
            }
            val chosen =
                when {
                    onlyItem != null -> candidates.filter { it.id == onlyItem }
                    else -> candidates.filter { it.kind != ItemKind.Audio }.ifEmpty { candidates.filter { it.kind == ItemKind.Audio } }
                }
            for (item in chosen) {
                if (dao.get(serverId, userId, item.id)?.state.let {
                        it == DownloadState.COMPLETE || it == DownloadState.QUEUED ||
                            it == DownloadState.RUNNING
                    }
                ) {
                    already++
                    continue
                }
                val bytes = api.itemFiles(item.id).filter { !it.missing }.sumOf { it.size }
                items += PlannedItem(item.id, workId, item.kind, work.title, work.subtitle, work.coverUrl, bytes)
            }
        }
        return DownloadPlan(items, already)
    }

    /** Queues the items of [plan], unless the storage limit or the free space says no. */
    suspend fun enqueue(plan: DownloadPlan): EnqueueResult {
        if (plan.items.isEmpty()) return EnqueueResult.NothingToDo
        val current = settings()
        val used = dao.usedBytes(serverId, userId)
        val pending = dao.pendingBytes(serverId, userId)
        val needed = plan.totalBytes
        if (current.limitBytes > 0 && used + pending + needed > current.limitBytes) {
            return EnqueueResult.OverLimit(needed, current.limitBytes, used + pending)
        }
        val free = usableSpace(filesDir.also { it.mkdirs() })
        if (needed + pending + MIN_FREE_BYTES > free) return EnqueueResult.NoSpace(needed + pending, free)
        val now = clock()
        for ((index, item) in plan.items.withIndex()) {
            dao.upsert(
                DownloadEntity(
                    serverId,
                    userId,
                    item.itemId,
                    item.workId,
                    item.kind.wire,
                    item.title,
                    item.subtitle,
                    item.coverPath,
                    DownloadState.QUEUED,
                    bytes = 0,
                    totalBytes = item.bytes,
                    pageWidth = current.comicWidth,
                    error = null,
                    createdAt = now,
                    completedAt = 0,
                ),
            )
            // The first of a tap starts at once; the rest of a series or folder are ordinary background work.
            scheduler.schedule(serverId, userId, item.itemId, expedited = index == 0)
        }
        return EnqueueResult.Queued(plan.items.size)
    }

    /** Puts a failed download back in the queue. */
    suspend fun retry(itemId: Long) {
        val row = dao.get(serverId, userId, itemId) ?: return
        dao.upsert(row.copy(state = DownloadState.QUEUED, error = null))
        scheduler.schedule(serverId, userId, itemId, expedited = true)
    }

    private suspend fun unfinished() =
        dao.all(serverId, userId).filter { it.state == DownloadState.QUEUED || it.state == DownloadState.RUNNING }

    /** The user changed the Wi-Fi rule: what is queued or running starts over under the new one. */
    suspend fun rescheduleWaiting() {
        for (row in unfinished()) {
            dao.upsert(row.copy(state = DownloadState.QUEUED, error = null))
            scheduler.schedule(serverId, userId, row.itemId)
        }
    }

    /** At sign-in: a queued download without a job that will run it gets one. */
    suspend fun repair() {
        for (row in unfinished()) {
            if (!scheduler.isScheduled(serverId, userId, row.itemId)) scheduler.schedule(serverId, userId, row.itemId)
        }
    }

    suspend fun markWaitingForWifi(itemId: Long) {
        val row = dao.get(serverId, userId, itemId) ?: return
        dao.upsert(row.copy(state = DownloadState.QUEUED, error = DownloadState.WAITING_FOR_WIFI))
    }

    /**
     * Starts the downloads that wait for Wi-Fi, if [network] allows now. Returns how many still wait.
     */
    suspend fun resumeWaiting(network: NetworkPolicy): Int {
        val waiting = dao.all(serverId, userId).filter {
            it.state == DownloadState.QUEUED && it.error == DownloadState.WAITING_FOR_WIFI
        }
        if (waiting.isEmpty() || !network.allows(settings().wifiOnly)) return waiting.size
        for (row in waiting) {
            dao.upsert(row.copy(error = null))
            scheduler.schedule(serverId, userId, row.itemId)
        }
        return 0
    }

    suspend fun delete(itemId: Long) {
        scheduler.cancel(serverId, userId, itemId)
        withContext(Dispatchers.IO) { dirOf(itemId).deleteRecursively() }
        dao.delete(serverId, userId, itemId)
    }

    suspend fun deleteAll() {
        for (row in dao.all(serverId, userId)) scheduler.cancel(serverId, userId, row.itemId)
        withContext(Dispatchers.IO) { DownloadLayout.userDir(filesDir, serverId, userId).deleteRecursively() }
        for (row in dao.all(serverId, userId)) dao.delete(serverId, userId, row.itemId)
    }

    // ---- the job ----

    /** Fetches [itemId] (continuing what is on disk). Called by the background job; safe to call again. */
    suspend fun run(
        itemId: Long,
        onProgress: suspend (bytes: Long, total: Long) -> Unit = { _, _ -> },
    ): RunResult {
        val row = dao.get(serverId, userId, itemId) ?: return RunResult.Gone
        if (row.state == DownloadState.COMPLETE && verify(itemId)) return RunResult.Complete
        dao.upsert(row.copy(state = DownloadState.RUNNING, error = null))
        val dir = dirOf(itemId)
        return try {
            val manifest = prepare(row, dir)
            val result = fetchAll(row, manifest, dir, onProgress)
            if (result != null) return result
            if (!verify(itemId)) return fail(row, DownloadError.FILES_MISMATCH, retry = true)
            val now = clock()
            val bytes = DownloadLayout.sizeOf(dir)
            dao.upsert(row.copy(state = DownloadState.COMPLETE, bytes = bytes, totalBytes = bytes, error = null, completedAt = now))
            RunResult.Complete
        } catch (e: CancellationException) {
            requeueStopped(itemId)
            throw e
        } catch (e: ApiException) {
            when {
                e.isUnauthorized -> {
                    onUnauthorized()
                    fail(row, DownloadError.SIGNED_OUT, retry = true)
                }

                e.status == 404 || e.status == 403 -> {
                    removeLocal(itemId)
                    RunResult.AccessLost
                }

                e.status in 400..499 && e.status != 408 && e.status != 429 -> {
                    fail(row, e.storedError(), retry = false)
                }

                else -> {
                    fail(row, e.storedError(), retry = true)
                }
            }
        } catch (e: IOException) {
            // Cancelling closes the connection, and the read can fail before the cancellation is seen.
            if (!currentCoroutineContext().isActive) {
                requeueStopped(itemId)
                currentCoroutineContext().ensureActive()
            }
            fail(row, (e as? DownloadException)?.code ?: e.message ?: DownloadError.NETWORK, retry = true)
        }
    }

    /** Stopped (by the system, the network rule or the user): what is on disk stays for the next try. */
    private suspend fun requeueStopped(itemId: Long) {
        withContext(NonCancellable) {
            dao.get(serverId, userId, itemId)?.let {
                if (it.state == DownloadState.RUNNING) dao.upsert(it.copy(state = DownloadState.QUEUED))
            }
        }
    }

    private suspend fun fail(
        row: DownloadEntity,
        reason: String,
        retry: Boolean,
    ): RunResult {
        val current = dao.get(serverId, userId, row.itemId) ?: return RunResult.Gone
        dao.upsert(current.copy(state = if (retry) DownloadState.QUEUED else DownloadState.FAILED, error = reason))
        return if (retry) RunResult.Retry(reason) else RunResult.Failed(reason)
    }

    /** Looks the item up on the server and writes the manifest (kept from the first attempt when it is already there). */
    private suspend fun prepare(
        row: DownloadEntity,
        dir: File,
    ): DownloadManifest {
        val itemId = row.itemId
        val item = api.item(itemId)
        val kind = item.kind
        val files = api.itemFiles(itemId).filter { !it.missing }
        val chosen =
            when {
                kind == ItemKind.Audio -> {
                    app.moreader.audio.AudiobookLoader
                        .sortTracks(files)
                }

                kind == ItemKind.Comic -> {
                    emptyList()
                }

                else -> {
                    files.take(1)
                }
            }
        if (kind != ItemKind.Comic &&
            chosen.isEmpty()
        ) {
            throw ApiException(404, "file_missing", "The server has no file for this item right now.")
        }
        val previous = withContext(Dispatchers.IO) { DownloadManifest.read(dir) }
        val manifest =
            DownloadManifest(
                itemId = itemId,
                workId = item.workId,
                kind = kind.wire,
                item = item,
                work =
                    runCatching { api.work(item.workId) }.onFailure { if (it is CancellationException) throw it }.getOrNull()
                        ?: previous?.work,
                files = chosen.map { it.toManifest(previous) },
                chapters = if (kind == ItemKind.Audio) runCatching { api.chapters(itemId) }.getOrNull().orEmpty() else emptyList(),
                pages = if (kind == ItemKind.Comic) api.pages(itemId).pages else emptyList(),
                pageWidth = row.pageWidth,
                savedAt = clock(),
            )
        withContext(Dispatchers.IO) { manifest.write(dir) }
        return manifest
    }

    private fun FileDto.toManifest(previous: DownloadManifest?): ManifestFile {
        val name = DownloadLayout.fileName(id, path)
        val same = previous?.files?.firstOrNull { it.fileId == id && it.size == size }
        return ManifestFile(id, path, name, size, contentType, durationS, trackNo, etag = same?.etag.orEmpty())
    }

    /** Fetches the cover, the files or the pages. Null when everything is on disk; otherwise why it stopped. */
    private suspend fun fetchAll(
        row: DownloadEntity,
        manifest: DownloadManifest,
        dir: File,
        onProgress: suspend (Long, Long) -> Unit,
    ): RunResult? {
        val itemId = row.itemId
        var total = if (manifest.kind == ItemKind.Comic.wire) row.totalBytes else manifest.files.sumOf { it.size }
        var base = 0L
        var lastReport = 0L
        var lastAt = 0L

        suspend fun report(done: Long) {
            val now = clock()
            if (done - lastReport < REPORT_BYTES && now - lastAt < REPORT_MS) return
            lastReport = done
            lastAt = now
            dao.progress(serverId, userId, itemId, done, total)
            onProgress(done, total)
        }

        manifest.item?.coverUrl?.let { cover ->
            try {
                fetcher.fetch(api.resolve(cover, mapOf("size" to "full")), File(dir, DownloadLayout.COVER), 0)
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                // a missing cover is not a missing book
            }
        }
        if (manifest.kind == ItemKind.Comic.wire) {
            for (page in manifest.pages) {
                val url = api.pageUrl(itemId, page.index, manifest.pageWidth)
                val fetched = fetcher.fetch(url, File(dir, DownloadLayout.pageName(page.index)), 0) { report(base + it) }
                base += fetched.bytes
                report(base)
            }
            total = base
        } else {
            val updated = manifest.files.toMutableList()
            for ((i, f) in manifest.files.withIndex()) {
                val fetched = fetcher.fetch(api.fileUrl(f.fileId), File(dir, f.name), f.size) { report(base + it) }
                base += fetched.bytes
                updated[i] = f.copy(etag = fetched.etag)
                report(base)
            }
            withContext(Dispatchers.IO) { manifest.copy(files = updated).write(dir) }
        }
        dao.progress(serverId, userId, itemId, base, total)
        onProgress(base, total)
        return null
    }

    // ---- what is on disk ----

    /** Every file the manifest lists is there at the size the server listed (every page is there and not empty). */
    suspend fun verify(itemId: Long): Boolean =
        withContext(Dispatchers.IO) {
            val dir = dirOf(itemId)
            val manifest = DownloadManifest.read(dir) ?: return@withContext false
            if (manifest.kind == ItemKind.Comic.wire) {
                manifest.pages.isNotEmpty() &&
                    manifest.pages.all { File(dir, DownloadLayout.pageName(it.index)).let { f -> f.isFile && f.length() > 0 } }
            } else {
                manifest.files.isNotEmpty() && manifest.files.all { File(dir, it.name).let { f -> f.isFile && f.length() == it.size } }
            }
        }

    private suspend fun completeRow(itemId: Long): DownloadEntity? =
        dao.get(serverId, userId, itemId)?.takeIf { it.state == DownloadState.COMPLETE }

    override suspend fun directory(itemId: Long): File? {
        completeRow(itemId) ?: return null
        return dirOf(itemId).takeIf { verify(itemId) }
    }

    override suspend fun manifest(itemId: Long): DownloadManifest? {
        val dir = directory(itemId) ?: return null
        return withContext(Dispatchers.IO) { DownloadManifest.read(dir) }
    }

    override suspend fun bookFile(itemId: Long): LocalBookFile? {
        val dir = directory(itemId) ?: return null
        val manifest = withContext(Dispatchers.IO) { DownloadManifest.read(dir) } ?: return null
        val file = manifest.files.firstOrNull() ?: return null
        return LocalBookFile(File(dir, file.name), file.path.substringAfterLast('/'))
    }

    /** The downloaded cover of an item, if there is one. */
    fun coverFile(itemId: Long): File? = File(dirOf(itemId), DownloadLayout.COVER).takeIf { it.isFile && it.length() > 0 }

    // ---- access and freshness ----

    /**
     * Removes the downloads whose item the server no longer shows this user (404 or 403): an admin changed the access,
     * or the file left the library. Stops quietly when the server cannot be reached. Returns the removed item ids.
     */
    suspend fun verifyAccess(): List<Long> {
        val removed = mutableListOf<Long>()
        for (row in dao.all(serverId, userId)) {
            try {
                api.item(row.itemId)
            } catch (e: CancellationException) {
                throw e
            } catch (e: ApiException) {
                if (e.isUnauthorized) {
                    onUnauthorized()
                    return removed
                }
                if (e.status == 404 || e.status == 403) {
                    removeLocal(row.itemId)
                    removed += row.itemId
                }
            } catch (_: IOException) {
                return removed
            }
        }
        return removed
    }

    /** Called when the server answered 404 or 403 for an item the app holds: its download goes. */
    suspend fun onItemGone(itemId: Long) {
        if (dao.get(serverId, userId, itemId) != null) removeLocal(itemId)
    }

    /** The server says the work is gone for this user (404): every download of its items goes. */
    suspend fun onWorkGone(workId: Long) {
        for (row in dao.all(serverId, userId).filter { it.workId == workId }) removeLocal(row.itemId)
    }

    private suspend fun removeLocal(itemId: Long) {
        scheduler.cancel(serverId, userId, itemId)
        withContext(Dispatchers.IO) { dirOf(itemId).deleteRecursively() }
        dao.delete(serverId, userId, itemId)
    }

    /**
     * Compares the downloaded books and audiobooks with the server: a different size or a different ETag means the file
     * changed, and the download is fetched again. Returns the item ids that were queued again.
     */
    suspend fun checkForUpdates(): List<Long> {
        val stale = mutableListOf<Long>()
        for (row in dao.all(serverId, userId).filter { it.state == DownloadState.COMPLETE && it.kind != ItemKind.Comic.wire }) {
            val manifest = manifest(row.itemId) ?: continue
            try {
                val listed = api.itemFiles(row.itemId).filter { !it.missing }.associateBy { it.id }
                var changed = manifest.files.any { f -> listed[f.fileId]?.size != f.size }
                if (!changed) {
                    changed = manifest.files.any { f -> fetcher.check(api.fileUrl(f.fileId), f.etag) == false }
                }
                if (changed) stale += row.itemId
            } catch (e: CancellationException) {
                throw e
            } catch (e: ApiException) {
                if (e.status == 404 || e.status == 403) removeLocal(row.itemId)
            } catch (_: IOException) {
                break
            }
        }
        for (id in stale) {
            val row = dao.get(serverId, userId, id) ?: continue
            withContext(Dispatchers.IO) { dirOf(id).deleteRecursively() }
            dao.upsert(row.copy(state = DownloadState.QUEUED, bytes = 0, error = null))
            scheduler.schedule(serverId, userId, id)
        }
        return stale
    }

    companion object {
        /** Room left on the device after the downloads. */
        const val MIN_FREE_BYTES = 100L * 1024 * 1024
        private const val REPORT_BYTES = 256L * 1024
        private const val REPORT_MS = 500L
    }
}

/** The server's code when the screens have words for it, else what it said. */
private fun ApiException.storedError(): String = code?.takeIf { serverErrorRes(it) != null } ?: message.orEmpty()
