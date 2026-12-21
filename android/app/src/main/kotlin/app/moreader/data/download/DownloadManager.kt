package app.moreader.data.download

import app.moreader.data.api.ApiException
import app.moreader.data.api.FileDto
import app.moreader.data.api.MoreaderApi
import app.moreader.data.db.DownloadEntity
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.model.ItemKind
import app.moreader.data.net.NetworkPolicy
import app.moreader.data.repo.toBookFormat
import app.moreader.data.sync.saysFinished
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.isActive
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import java.io.File
import java.io.IOException
import java.util.concurrent.ConcurrentHashMap

object DownloadState {
    const val QUEUED = "queued"
    const val RUNNING = "running"
    const val COMPLETE = "complete"
    const val FAILED = "failed"

    /** In a queued row's `error`: it waits because "Wi-Fi only" does not allow the network. */
    const val WAITING_FOR_WIFI = "waiting-for-wifi"
}

/** Who runs an unfinished download (the `runner` column): every item has exactly one owner. */
object DownloadRunner {
    /** Nobody yet: it waits its turn in a request for several items. */
    const val HELD = ""

    /** A WorkManager job of its own. */
    const val WORK = "work"

    /** The user-initiated job that transfers its whole request (Android 14+). */
    const val JOB = "job"
}

/** Whether [row] waits for other items of its request to finish first. [all] are the account's downloads. */
fun waitsItsTurn(
    row: DownloadEntity,
    all: List<DownloadEntity>,
): Boolean =
    row.state == DownloadState.QUEUED &&
        row.error == null &&
        (
            row.runner == DownloadRunner.HELD ||
                (
                    row.runner == DownloadRunner.JOB &&
                        all.any { it.batchId == row.batchId && it.itemId != row.itemId && it.state == DownloadState.RUNNING }
                )
        )

/** Starts and stops the background jobs (WorkManager and JobScheduler in the app, a fake in tests). */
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

    /**
     * Hands a whole request for several items to one user-initiated data transfer job. False when that is not possible
     * now (Android below 14, the app not on screen, the system refuses): the items then get WorkManager jobs.
     */
    fun scheduleBatch(
        serverId: Long,
        userId: Long,
        batchId: Long,
        /** Bytes still to fetch, about. */
        bytes: Long,
    ): Boolean = false

    /** Whether the job of [batchId] is still there (waiting or running). */
    fun isBatchScheduled(batchId: Long): Boolean = false

    fun cancelBatch(batchId: Long) {}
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

/** What removing some downloads would free. */
data class Removal(
    val itemIds: List<Long>,
    val bytes: Long,
)

/** How far a request for several items is. */
data class BatchProgress(
    val items: Int,
    val done: Int,
    val bytes: Long,
    val total: Long,
)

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
    /** Whether a reader or the player has the item open now: its files are not removed under it. */
    private val isOpen: (Long) -> Boolean = { false },
) : LocalDownloads {
    private val dao = db.downloads()
    private val personal = db.personal()

    /** One at a time decides which item of a request goes next. */
    private val queueLock = Mutex()

    /** One transfer per item, whoever asks: a job that is stopping and its replacement do not write the same file. */
    private val itemLocks = ConcurrentHashMap<Long, Mutex>()

    private fun dirOf(itemId: Long) = DownloadLayout.itemDir(filesDir, serverId, userId, itemId)

    fun observeAll(): Flow<List<DownloadEntity>> = dao.observeAll(serverId, userId)

    fun observe(itemId: Long): Flow<DownloadEntity?> = dao.observe(serverId, userId, itemId)

    suspend fun usedBytes(): Long = dao.usedBytes(serverId, userId)

    suspend fun titleOf(itemId: Long): String? = dao.get(serverId, userId, itemId)?.title

    suspend fun row(itemId: Long): DownloadEntity? = dao.get(serverId, userId, itemId)

    suspend fun rowsOfWork(workId: Long): List<DownloadEntity> = dao.all(serverId, userId).filter { it.workId == workId }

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
            val work =
                try {
                    api.work(workId)
                } catch (e: ApiException) {
                    // One book of a series or folder that is gone does not stop the others.
                    if (workIds.size > 1 && (e.status == 404 || e.status == 403)) continue
                    throw e
                }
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
                val row = dao.get(serverId, userId, item.id)
                if (row != null && row.state != DownloadState.FAILED) {
                    // Asked for again while it waited to be removed: it stays.
                    if (row.removeWhenClosed) keep(row.itemId)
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
        // Several items make one request with a reading order; one item is just a tap.
        val batchId = if (plan.items.size > 1) newBatchId(now) else 0L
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
                    batchId = batchId,
                    queuePos = index,
                    runner = if (batchId == 0L) DownloadRunner.WORK else DownloadRunner.HELD,
                ),
            )
        }
        if (batchId == 0L) {
            scheduler.schedule(serverId, userId, plan.items.first().itemId, expedited = true)
        } else {
            startBatch(batchId, expediteFirst = true)
        }
        return EnqueueResult.Queued(plan.items.size)
    }

    private suspend fun newBatchId(now: Long): Long = maxOf(now, (dao.all(serverId, userId).maxOfOrNull { it.batchId } ?: 0) + 1)

    /** Puts a failed download back in the queue. It is a tap of its own: it starts at once. */
    suspend fun retry(itemId: Long) {
        val row = dao.get(serverId, userId, itemId) ?: return
        dao.upsert(
            row.copy(state = DownloadState.QUEUED, error = null, batchId = 0, queuePos = 0, runner = DownloadRunner.WORK),
        )
        scheduler.schedule(serverId, userId, itemId, expedited = true)
    }

    // ---- the queue of a request for several items ----

    /**
     * Starts a request: one user-initiated job for all of it when the scheduler can (Android 14+, app on screen),
     * otherwise WorkManager jobs for the first [BULK_CONCURRENCY] items, the next one as each ends ([advance]).
     */
    private suspend fun startBatch(
        batchId: Long,
        expediteFirst: Boolean = false,
    ) {
        val started =
            queueLock.withLock {
                val rows = unfinished().filter { it.batchId == batchId }
                if (rows.size < 2) return@withLock false
                // Written before the job is asked for: it may start at once and look for its items.
                for (row in rows) dao.upsert(row.copy(runner = DownloadRunner.JOB))
                val left = rows.sumOf { (it.totalBytes - it.bytes).coerceAtLeast(0) }
                scheduler.scheduleBatch(serverId, userId, batchId, left).also { taken ->
                    if (!taken) for (row in rows) dao.upsert(row.copy(runner = DownloadRunner.HELD))
                }
            }
        if (!started) advance(expediteFirst)
    }

    /** Gives the next items of each request a WorkManager job, up to [BULK_CONCURRENCY] at a time. */
    suspend fun advance(expediteFirst: Boolean = false) {
        queueLock.withLock {
            val batches = unfinished().filter { it.batchId != 0L }.groupBy { it.batchId }
            for (rows in batches.values) {
                if (rows.any { it.runner == DownloadRunner.JOB }) continue
                val free = BULK_CONCURRENCY - rows.count { it.runner == DownloadRunner.WORK }
                if (free <= 0) continue
                val next = rows.filter { it.runner == DownloadRunner.HELD }.sortedBy { it.queuePos }.take(free)
                for ((index, row) in next.withIndex()) {
                    dao.upsert(row.copy(runner = DownloadRunner.WORK))
                    scheduler.schedule(serverId, userId, row.itemId, expedited = expediteFirst && index == 0)
                }
            }
        }
    }

    /** The unfinished items of the user-initiated job for [batchId], in reading order. */
    suspend fun jobRows(batchId: Long): List<DownloadEntity> =
        unfinished().filter { it.batchId == batchId && it.runner == DownloadRunner.JOB }.sortedBy { it.queuePos }

    /** The job of [batchId] cannot go on (no Wi-Fi, or it is gone): WorkManager takes its items, in the same order. */
    suspend fun releaseBatch(batchId: Long) {
        queueLock.withLock {
            for (row in jobRows(batchId)) {
                dao.upsert(row.copy(state = DownloadState.QUEUED, error = null, runner = DownloadRunner.HELD))
            }
        }
        advance()
    }

    /** Bytes done and expected over everything that was asked for in [batchId], for its notification. */
    suspend fun batchProgress(batchId: Long): BatchProgress {
        val rows = dao.all(serverId, userId).filter { it.batchId == batchId }
        return BatchProgress(
            items = rows.size,
            done = rows.count { it.state == DownloadState.COMPLETE },
            bytes = rows.sumOf { it.bytes },
            total = rows.sumOf { maxOf(it.totalBytes, it.bytes) },
        )
    }

    /** A download that failed too often: shown as failed (its files stay), and the next one of its request starts. */
    suspend fun giveUp(itemId: Long) {
        val row = dao.get(serverId, userId, itemId) ?: return
        if (row.state != DownloadState.COMPLETE) dao.upsert(row.copy(state = DownloadState.FAILED))
        advance()
    }

    private suspend fun unfinished() =
        dao.all(serverId, userId).filter { it.state == DownloadState.QUEUED || it.state == DownloadState.RUNNING }

    /** The user changed the Wi-Fi rule: what is queued or running starts over under the new one, in the same order. */
    suspend fun rescheduleWaiting() {
        val rows = unfinished()
        for (batch in rows.filter { it.runner == DownloadRunner.JOB }.map { it.batchId }.distinct()) {
            scheduler.cancelBatch(batch)
        }
        for (row in rows) {
            if (row.batchId == 0L) {
                dao.upsert(row.copy(state = DownloadState.QUEUED, error = null, runner = DownloadRunner.WORK))
                scheduler.schedule(serverId, userId, row.itemId)
            } else {
                scheduler.cancel(serverId, userId, row.itemId)
                dao.upsert(row.copy(state = DownloadState.QUEUED, error = null, runner = DownloadRunner.HELD))
            }
        }
        for (batch in rows.map { it.batchId }.filter { it != 0L }.distinct()) startBatch(batch)
    }

    /**
     * At sign-in (also after a reboot or a killed process): an unfinished download without a job that will run it gets
     * one. A persisted user-initiated job that survived is left alone.
     */
    suspend fun repair() {
        val rows = unfinished()
        for (row in rows.filter { it.runner == DownloadRunner.WORK }) {
            if (!scheduler.isScheduled(serverId, userId, row.itemId)) scheduler.schedule(serverId, userId, row.itemId)
        }
        for (batch in rows.filter { it.runner == DownloadRunner.JOB }.map { it.batchId }.distinct()) {
            if (!scheduler.isBatchScheduled(batch)) releaseBatch(batch)
        }
        advance()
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

    // ---- removing ----

    /**
     * The user removes a download. A complete one that is open in a reader or the player is only marked, and goes when
     * it is closed ([removePending]).
     */
    suspend fun delete(itemId: Long) {
        val row = dao.get(serverId, userId, itemId)
        if (row != null && row.state == DownloadState.COMPLETE && isOpen(itemId)) {
            dao.setRemoveWhenClosed(serverId, userId, itemId, true)
            return
        }
        removeLocal(itemId)
    }

    /** Removes what was marked while it was open and is closed now. */
    suspend fun removePending() {
        for (row in dao.all(serverId, userId).filter { it.removeWhenClosed && !isOpen(it.itemId) }) {
            removeLocal(row.itemId)
        }
    }

    /** The book is wanted after all: no removal at close. */
    suspend fun keep(itemId: Long) = dao.setRemoveWhenClosed(serverId, userId, itemId, false)

    suspend fun markOpened(itemId: Long) = dao.setOpened(serverId, userId, itemId, clock())

    /** Removes everything (what is open goes when it is closed). */
    suspend fun deleteAll() {
        val rows = dao.all(serverId, userId)
        for (batch in rows.filter { it.runner == DownloadRunner.JOB }.map { it.batchId }.distinct()) {
            scheduler.cancelBatch(batch)
        }
        // Held items first, so that removing the running ones does not start them.
        for (row in rows.sortedBy { it.runner == DownloadRunner.WORK }) delete(row.itemId)
        if (dao.all(serverId, userId).isEmpty()) {
            withContext(Dispatchers.IO) { DownloadLayout.userDir(filesDir, serverId, userId).deleteRecursively() }
        }
    }

    /** What removing all downloads of these works would free. */
    suspend fun removalOf(workIds: Set<Long>): Removal {
        val rows = dao.all(serverId, userId).filter { it.workId in workIds }
        val bytes = withContext(Dispatchers.IO) { rows.sumOf { DownloadLayout.sizeOf(dirOf(it.itemId)) } }
        return Removal(rows.map { it.itemId }, bytes)
    }

    /** The downloaded works the user has finished reading (or listening to). */
    suspend fun finishedWorkIds(): Set<Long> =
        dao
            .all(serverId, userId)
            .map { it.workId }
            .distinct()
            .filter { personal.readsOf(serverId, it).saysFinished() }
            .toSet()

    /** Removes the downloads of finished books. */
    suspend fun removeFinished() {
        for (id in removalOf(finishedWorkIds()).itemIds) delete(id)
    }

    /** The works the user has finished, as the reads change. */
    fun observeFinishedWorkIds(): Flow<Set<Long>> =
        personal.observeAllReads(serverId).map { reads ->
            reads.groupBy { it.workId }.filterValues { it.saysFinished() }.keys
        }

    /** Room left on the device for more downloads. */
    suspend fun freeBytes(): Long = withContext(Dispatchers.IO) { usableSpace(filesDir.also { it.mkdirs() }) }

    // ---- the job ----

    /**
     * Fetches [itemId] (continuing what is on disk). Called by the background job; safe to call again, and one call per
     * item runs at a time. When it ends for good, the next item of its request starts.
     */
    suspend fun run(
        itemId: Long,
        onProgress: suspend (bytes: Long, total: Long) -> Unit = { _, _ -> },
    ): RunResult {
        val result = itemLocks.getOrPut(itemId) { Mutex() }.withLock { transfer(itemId, onProgress) }
        if (result !is RunResult.Retry) withContext(NonCancellable) { advance() }
        return result
    }

    private suspend fun transfer(
        itemId: Long,
        onProgress: suspend (Long, Long) -> Unit,
    ): RunResult {
        val row = dao.get(serverId, userId, itemId) ?: return RunResult.Gone
        if (row.state == DownloadState.COMPLETE && verify(itemId)) return RunResult.Complete
        dao.upsert(row.copy(state = DownloadState.RUNNING, error = null))
        val dir = dirOf(itemId)
        return try {
            val manifest = prepare(row, dir)
            val result = fetchAll(row, manifest, dir, onProgress)
            if (result != null) return result
            if (!verify(itemId)) return fail(row, "The files on disk do not match what the server listed.", retry = true)
            val now = clock()
            val bytes = DownloadLayout.sizeOf(dir)
            // The row as it is now (opened, or its queue changed, meanwhile), and not one that was deleted.
            val current = dao.get(serverId, userId, itemId) ?: return RunResult.Gone
            dao.upsert(current.copy(state = DownloadState.COMPLETE, bytes = bytes, totalBytes = bytes, error = null, completedAt = now))
            RunResult.Complete
        } catch (e: CancellationException) {
            requeueStopped(itemId)
            throw e
        } catch (e: ApiException) {
            when {
                e.isUnauthorized -> {
                    onUnauthorized()
                    fail(row, "Signed out.", retry = true)
                }

                e.status == 404 || e.status == 403 -> {
                    removeLocal(itemId)
                    RunResult.AccessLost
                }

                e.status in 400..499 && e.status != 408 && e.status != 429 -> {
                    fail(row, e.message.orEmpty(), retry = false)
                }

                else -> {
                    fail(row, e.message.orEmpty(), retry = true)
                }
            }
        } catch (e: IOException) {
            // Cancelling closes the connection, and the read can fail before the cancellation is seen.
            if (!currentCoroutineContext().isActive) {
                requeueStopped(itemId)
                currentCoroutineContext().ensureActive()
            }
            fail(row, e.message ?: "Network error", retry = true)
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
        // The cancelled job may be the caller (access lost): finish the removal and start what is next all the same.
        withContext(NonCancellable) {
            val batch = dao.get(serverId, userId, itemId)?.batchId ?: 0
            withContext(Dispatchers.IO) { dirOf(itemId).deleteRecursively() }
            dao.delete(serverId, userId, itemId)
            if (batch != 0L) advance()
        }
    }

    /**
     * Compares the downloaded books and audiobooks with the server: a different size or a different ETag means the file
     * changed, and the download is fetched again. Returns the item ids that were queued again.
     */
    suspend fun checkForUpdates(): List<Long> {
        val stale = mutableListOf<Long>()
        val downloaded = dao.all(serverId, userId).filter { it.state == DownloadState.COMPLETE && it.kind != ItemKind.Comic.wire }
        for (row in downloaded) {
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
        // What is open is not replaced under the reader: the next check finds it again.
        stale.removeAll { isOpen(it) }
        for (id in stale) {
            val row = dao.get(serverId, userId, id) ?: continue
            withContext(Dispatchers.IO) { dirOf(id).deleteRecursively() }
            dao.upsert(
                row.copy(state = DownloadState.QUEUED, bytes = 0, error = null, batchId = 0, queuePos = 0, runner = DownloadRunner.WORK),
            )
            scheduler.schedule(serverId, userId, id)
        }
        return stale
    }

    companion object {
        /** How many items of one request for several are transferred at a time. */
        const val BULK_CONCURRENCY = 2

        /** Room left on the device after the downloads. */
        const val MIN_FREE_BYTES = 100L * 1024 * 1024
        private const val REPORT_BYTES = 256L * 1024
        private const val REPORT_MS = 500L
    }
}
