package app.moreader.data.download

import android.system.ErrnoException
import android.system.OsConstants
import app.moreader.data.api.ApiException
import app.moreader.data.api.BadResponseException
import app.moreader.data.api.FileDto
import app.moreader.data.api.MoreaderApi
import app.moreader.data.api.serverErrorRes
import app.moreader.data.asItIsNow
import app.moreader.data.db.DownloadEntity
import app.moreader.data.db.JournalCacheEntity
import app.moreader.data.db.LibraryDao
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.model.ItemKind
import app.moreader.data.net.NetworkPolicy
import app.moreader.data.repo.BookCache
import app.moreader.data.repo.toBookFormat
import app.moreader.data.sync.saysFinished
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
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
import java.nio.file.Files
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
    /**
     * Bytes still to fetch: what the item's files hold on the server (a comic's pages are fetched at a chosen width: about
     * this much or less) without [onDisk].
     */
    val bytes: Long,
    /** Bytes of it an earlier, unfinished attempt left on the device. */
    val onDisk: Long = 0,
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

/** How taking files that are on the device as a download went. */
enum class AdoptResult {
    Adopted,

    /** No hard link, and no room for a copy. */
    NoSpace,

    Failed,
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

    /** Asks the server for a downloaded comic's page list again; what the phone has after that. */
    suspend fun refreshPages(itemId: Long): DownloadManifest? = manifest(itemId)
}

/** Where the download of a book the server deleted goes (ADR 0030): the books of the phone. */
interface DeletedCopies {
    /**
     * Makes the complete download of [row] in [dir] a book of the phone, with its position and marks, leaving the
     * download as it is. False: not now (no room, say); safe to call again.
     */
    suspend fun keep(
        row: DownloadEntity,
        dir: File,
    ): Boolean

    /** The server items that became such books for this account: none of their download's files are needed. */
    suspend fun keptItems(): List<Long>
}

/**
 * Downloads for offline use of one account (ADR 0015). Items are fetched into
 * `filesDir/downloads/<server>/<user>/<item>/` by background jobs (the [DownloadScheduler]) that call [run]; the
 * manager keeps the bookkeeping in Room and answers the readers ([LocalDownloads]).
 *
 * Storage limit and free space are checked before anything is queued; a file is checked against the size the server
 * listed when it finishes and against its ETag later ([checkForUpdates]); a download whose item the server no longer
 * shows to this user (404 or 403) is removed ([verifyAccess], [run]), unless the server says it was deleted: then a
 * complete one is kept as a book of the phone ([checkDeleted], ADR 0030).
 */
class DownloadManager(
    private val filesDir: File,
    private val db: MoreaderDatabase,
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
    /** Bytes that count against the storage limit without being downloads: the books from the phone (ADR 0024). */
    private val otherBytes: suspend () -> Long = { 0 },
    /** How [adopt] links a file; nothing writes into a downloaded file in place, so a link is as good as a copy. */
    private val hardLink: (from: File, to: File) -> Unit = { from, to -> Files.createLink(to.toPath(), from.toPath()) },
    /** Null: there are no books of the phone, a deleted book's download is just removed. */
    private val deletedCopies: DeletedCopies? = null,
    /** Where the books that were only opened are cached ([BookCache]); those of deleted books go. */
    private val copiesDir: File? = null,
    /** An item has arrived: what goes with a download besides its files (the map of ADR 0040). */
    private val onComplete: suspend (itemId: Long, kind: String) -> Unit = { _, _ -> },
    /** An item's files are gone: what was kept with them elsewhere goes too. */
    private val onRemoved: suspend (itemId: Long) -> Unit = {},
) : LocalDownloads {
    private val dao = db.downloads()
    private val personal = db.personal()
    private val journal = db.journal()

    /** One at a time decides which item of a request goes next. */
    private val queueLock = Mutex()

    /** One transfer per item, whoever asks: a job that is stopping and its replacement do not write the same file. */
    private val itemLocks = ConcurrentHashMap<Long, Mutex>()

    /** The transfers in flight, so that a removal or a sign-out can stop one. */
    private val running = ConcurrentHashMap<Long, Transfer>()

    /** Signed out: nothing is queued or transferred any more ([close]). */
    @Volatile
    private var closed = false

    private class Transfer(
        val job: Job,
    ) {
        /** Stopped from here (its item is removed), not by whoever asked for the run. */
        @Volatile
        var removed = false
    }

    private fun lockOf(itemId: Long) = itemLocks.getOrPut(itemId) { Mutex() }

    /**
     * For what writes rows and then schedules them: it is not left half way when the screen that asked for it goes (its
     * view model's scope is cancelled), which would leave items that nothing will run.
     */
    private suspend fun <T> toTheEnd(block: suspend () -> T): T = withContext(NonCancellable) { block() }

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
                val size = api.itemFiles(item.id).filter { !it.missing }.sumOf { it.size }
                // What an earlier attempt left is neither fetched nor charged again.
                val onDisk = withContext(Dispatchers.IO) { DownloadLayout.sizeOf(dirOf(item.id)) }.coerceAtMost(size)
                items += PlannedItem(item.id, workId, item.kind, work.title, work.subtitle, work.coverUrl, size - onDisk, onDisk)
            }
        }
        return DownloadPlan(items, already)
    }

    /** Queues the items of [plan], unless the storage limit or the free space says no. */
    suspend fun enqueue(plan: DownloadPlan): EnqueueResult = toTheEnd { queue(plan) }

    private suspend fun queue(plan: DownloadPlan): EnqueueResult {
        if (plan.items.isEmpty() || closed) return EnqueueResult.NothingToDo
        val current = settings()
        // The rows these items have now are replaced: of what they count, only what is on disk stays.
        val replaced = plan.items.sumOf { dao.get(serverId, userId, it.itemId)?.bytes ?: 0 }
        val used = dao.usedBytes(serverId, userId) + otherBytes() - replaced + plan.items.sumOf { it.onDisk }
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
        dao.upsertAll(
            plan.items.mapIndexed { index, item ->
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
                    bytes = item.onDisk,
                    totalBytes = item.bytes + item.onDisk,
                    pageWidth = current.comicWidth,
                    error = null,
                    createdAt = now,
                    completedAt = 0,
                    batchId = batchId,
                    queuePos = index,
                    runner = if (batchId == 0L) DownloadRunner.WORK else DownloadRunner.HELD,
                )
            },
        )
        if (batchId == 0L) {
            scheduler.schedule(serverId, userId, plan.items.first().itemId, expedited = true)
        } else {
            startBatch(batchId, expediteFirst = true)
        }
        return EnqueueResult.Queued(plan.items.size)
    }

    private suspend fun newBatchId(now: Long): Long = maxOf(now, (dao.all(serverId, userId).maxOfOrNull { it.batchId } ?: 0) + 1)

    /** Puts a failed download back in the queue. It is a tap of its own: it starts at once. */
    suspend fun retry(itemId: Long) =
        toTheEnd {
            if (dao.queueAlone(serverId, userId, itemId) > 0) scheduler.schedule(serverId, userId, itemId, expedited = true)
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
                dao.setBatchRunner(serverId, userId, batchId, DownloadRunner.JOB)
                val left = rows.sumOf { (it.totalBytes - it.bytes).coerceAtLeast(0) }
                scheduler.scheduleBatch(serverId, userId, batchId, left).also { taken ->
                    if (!taken) dao.setBatchRunner(serverId, userId, batchId, DownloadRunner.HELD)
                }
            }
        if (!started) advance(expediteFirst)
    }

    /** Gives the next items of each request a WorkManager job, up to [BULK_CONCURRENCY] at a time. */
    suspend fun advance(expediteFirst: Boolean = false) =
        toTheEnd { queueLock.withLock { advanceLocked(expediteFirst) } }

    private suspend fun advanceLocked(expediteFirst: Boolean) {
        val batches = unfinished().filter { it.batchId != 0L }.groupBy { it.batchId }
        for (rows in batches.values) {
            if (rows.any { it.runner == DownloadRunner.JOB }) continue
            val free = BULK_CONCURRENCY - rows.count { it.runner == DownloadRunner.WORK }
            if (free <= 0) continue
            val next = rows.filter { it.runner == DownloadRunner.HELD }.sortedBy { it.queuePos }.take(free)
            for ((index, row) in next.withIndex()) {
                if (dao.setRunner(serverId, userId, row.itemId, DownloadRunner.WORK) == 0) continue
                scheduler.schedule(serverId, userId, row.itemId, expedited = expediteFirst && index == 0)
            }
        }
    }

    /** The unfinished items of the user-initiated job for [batchId], in reading order. */
    suspend fun jobRows(batchId: Long): List<DownloadEntity> =
        unfinished().filter { it.batchId == batchId && it.runner == DownloadRunner.JOB }.sortedBy { it.queuePos }

    /** The job of [batchId] cannot go on (no Wi-Fi, or it is gone): WorkManager takes its items, in the same order. */
    suspend fun releaseBatch(batchId: Long) =
        toTheEnd {
            queueLock.withLock { dao.releaseJob(serverId, userId, batchId) }
            advance()
        }

    /** Whether the server answers at all: tells a server that is down from items that fail on their own. */
    suspend fun serverAnswers(): Boolean =
        try {
            api.info()
            true
        } catch (e: CancellationException) {
            throw e
        } catch (_: Exception) {
            false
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
    suspend fun giveUp(itemId: Long) =
        toTheEnd {
            dao.giveUp(serverId, userId, itemId)
            advance()
        }

    private suspend fun unfinished() =
        dao.all(serverId, userId).filter { it.state == DownloadState.QUEUED || it.state == DownloadState.RUNNING }

    /** The user changed the Wi-Fi rule: what is queued or running starts over under the new one, in the same order. */
    suspend fun rescheduleWaiting() =
        toTheEnd {
            val rows = unfinished()
            for (batch in rows.filter { it.runner == DownloadRunner.JOB }.map { it.batchId }.distinct()) {
                scheduler.cancelBatch(batch)
            }
            for (row in rows) {
                if (row.batchId != 0L) scheduler.cancel(serverId, userId, row.itemId)
                if (dao.queueAgain(serverId, userId, row.itemId, error = null) == 0) continue
                val runner = if (row.batchId == 0L) DownloadRunner.WORK else DownloadRunner.HELD
                dao.setRunner(serverId, userId, row.itemId, runner)
                if (row.batchId == 0L) scheduler.schedule(serverId, userId, row.itemId)
            }
            for (batch in rows.map { it.batchId }.filter { it != 0L }.distinct()) startBatch(batch)
        }

    /**
     * At sign-in (also after a reboot or a killed process): an unfinished download without a job that will run it gets
     * one. A persisted user-initiated job that survived is left alone.
     */
    suspend fun repair() = toTheEnd { repairRows() }

    private suspend fun repairRows() {
        val rows = unfinished()
        for (row in rows.filter { it.runner == DownloadRunner.WORK }) {
            if (!scheduler.isScheduled(serverId, userId, row.itemId)) scheduler.schedule(serverId, userId, row.itemId)
        }
        for (batch in rows.filter { it.runner == DownloadRunner.JOB }.map { it.batchId }.distinct()) {
            if (!scheduler.isBatchScheduled(batch)) releaseBatch(batch)
        }
        advance()
        sweep()
    }

    /** Folders whose download is gone: a removal that was cut short after the row went. Nothing else would free the space. */
    private suspend fun sweep() {
        val folders = withContext(Dispatchers.IO) { DownloadLayout.userDir(filesDir, serverId, userId).list().orEmpty() }
        val known = dao.all(serverId, userId).mapTo(HashSet()) { it.itemId }
        for (itemId in folders.mapNotNull { it.toLongOrNull() }.filterNot { it in known }) {
            // Under the lock: files that are being taken as a download ([adopt]) get their row last.
            lockOf(itemId).withLock {
                if (!closed && dao.get(serverId, userId, itemId) == null) deleteFiles(itemId)
            }
        }
    }

    suspend fun markWaitingForWifi(itemId: Long) {
        dao.queueAgain(serverId, userId, itemId, DownloadState.WAITING_FOR_WIFI)
    }

    /**
     * Starts the downloads that wait for Wi-Fi, if [network] allows now. Returns how many still wait.
     */
    suspend fun resumeWaiting(network: NetworkPolicy): Int =
        toTheEnd {
            val waiting = dao.all(serverId, userId).filter {
                it.state == DownloadState.QUEUED && it.error == DownloadState.WAITING_FOR_WIFI
            }
            if (waiting.isEmpty() || !network.allows(settings().wifiOnly)) return@toTheEnd waiting.size
            for (row in waiting) {
                if (dao.clearError(serverId, userId, row.itemId, DownloadState.WAITING_FOR_WIFI) == 0) continue
                scheduler.schedule(serverId, userId, row.itemId)
            }
            0
        }

    // ---- removing ----

    /**
     * The user removes a download. A complete one that is open in a reader or the player is only marked, and goes when
     * it is closed ([removePending]).
     */
    suspend fun delete(itemId: Long) =
        toTheEnd {
            val row = dao.get(serverId, userId, itemId)
            if (row != null && row.state == DownloadState.COMPLETE && isOpen(itemId)) {
                dao.setRemoveWhenClosed(serverId, userId, itemId, true)
            } else {
                removeLocal(itemId)
            }
        }

    /**
     * [delete] for a removal that was decided earlier (a finished book): only what is still complete goes, a download
     * that is on its way again is not thrown away.
     */
    suspend fun deleteIfComplete(itemId: Long) =
        toTheEnd {
            if (dao.get(serverId, userId, itemId)?.state == DownloadState.COMPLETE) delete(itemId)
        }

    /** Removes what was marked while it was open and is closed now. */
    suspend fun removePending() =
        toTheEnd {
            val marked = dao.all(serverId, userId).filter {
                it.removeWhenClosed && it.state == DownloadState.COMPLETE && !isOpen(it.itemId)
            }
            for (row in marked) removeLocal(row.itemId)
        }

    /** The book is wanted after all: no removal at close. */
    suspend fun keep(itemId: Long) = dao.setRemoveWhenClosed(serverId, userId, itemId, false)

    suspend fun markOpened(itemId: Long) = dao.setOpened(serverId, userId, itemId, clock())

    /** Removes everything (what is open goes when it is closed). */
    suspend fun deleteAll() = toTheEnd { removeEverything() }

    private suspend fun removeEverything() {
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

    /**
     * What removing the complete downloads of these works would free. What is queued, running or cut off is not part of
     * it: finishing one format of a book does not throw away the other while it arrives.
     */
    suspend fun removalOf(workIds: Set<Long>): Removal {
        val rows = dao.all(serverId, userId).filter { it.workId in workIds && it.state == DownloadState.COMPLETE }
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
    suspend fun removeFinished() =
        toTheEnd {
            for (id in removalOf(finishedWorkIds()).itemIds) deleteIfComplete(id)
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
        val result = lockOf(itemId).withLock { stoppable(itemId, onProgress) }
        if (result !is RunResult.Retry) advance()
        return result
    }

    /** [transfer] as a coroutine of its own: removing the item stops it without stopping the job that asked. */
    private suspend fun stoppable(
        itemId: Long,
        onProgress: suspend (Long, Long) -> Unit,
    ): RunResult =
        coroutineScope {
            val job = async(start = CoroutineStart.LAZY) { transfer(itemId, onProgress) }
            val entry = Transfer(job)
            // Registered before the flag is read, and [close] sets it before looking: one of the two sees the other.
            running[itemId] = entry
            try {
                if (closed) {
                    job.cancel()
                    return@coroutineScope RunResult.Gone
                }
                job.await()
            } catch (e: CancellationException) {
                ensureActive() // the caller was stopped: pass it on
                if (!entry.removed) throw e // stopped from within ("Wi-Fi only"), which the caller looks for
                RunResult.Gone
            } finally {
                running.remove(itemId)
            }
        }

    private fun stopTransfer(itemId: Long) {
        running[itemId]?.let {
            it.removed = true
            it.job.cancel()
        }
    }

    /**
     * Sign-out: stops every transfer and returns when none writes any more, so that the files can be cleared. Nothing
     * is queued or transferred afterwards.
     */
    suspend fun close() {
        closed = true
        running.keys.asItIsNow().forEach(::stopTransfer)
        for (lock in itemLocks.values.asItIsNow()) lock.withLock { }
    }

    private suspend fun transfer(
        itemId: Long,
        onProgress: suspend (Long, Long) -> Unit,
    ): RunResult {
        val row = dao.get(serverId, userId, itemId) ?: return RunResult.Gone
        if (row.state == DownloadState.COMPLETE && verify(itemId)) return RunResult.Complete
        if (dao.setState(serverId, userId, itemId, DownloadState.RUNNING, error = null) == 0) return RunResult.Gone
        val dir = dirOf(itemId)
        return try {
            val manifest = prepare(row, dir)
            val result = fetchAll(row, manifest, dir, onProgress)
            if (result != null) return result
            if (!verify(itemId)) return fail(row, DownloadError.FILES_MISMATCH, retry = true)
            val now = clock()
            val bytes = DownloadLayout.sizeOf(dir)
            if (dao.complete(serverId, userId, itemId, bytes, completedAt = now) == 0) return RunResult.Gone
            noteHiddenPages(manifest)
            onComplete(itemId, row.kind)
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
                    // Unfinished, so it goes whether the book was deleted or not; with no answer, nothing changes yet.
                    if (askDeleted(listOf(itemId)) == null) {
                        fail(row, DownloadError.NETWORK, retry = true)
                    } else {
                        removeHeld(itemId)
                        RunResult.AccessLost
                    }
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
            val reason =
                when {
                    e is DownloadException -> e.code
                    e.isNoSpace() -> DownloadError.NO_SPACE
                    else -> e.message ?: DownloadError.NETWORK
                }
            fail(row, reason, retry = true)
        } catch (_: BadResponseException) {
            // A server of another version. A failure like any other: counted, and in the end shown, never "running" for ever.
            fail(row, DownloadError.UNREADABLE_ANSWER, retry = true)
        }
    }

    /** Stopped (by the system, the network rule or the user): what is on disk stays for the next try. */
    private suspend fun requeueStopped(itemId: Long) {
        toTheEnd { dao.requeueStopped(serverId, userId, itemId) }
    }

    private suspend fun fail(
        row: DownloadEntity,
        reason: String,
        retry: Boolean,
    ): RunResult {
        val state = if (retry) DownloadState.QUEUED else DownloadState.FAILED
        if (dao.setState(serverId, userId, row.itemId, state, reason) == 0) return RunResult.Gone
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
        val listed = if (kind == ItemKind.Comic) api.pages(itemId) else null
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
                chapters =
                    if (kind == ItemKind.Audio) {
                        runCatching { api.chapters(itemId) }.onFailure { if (it is CancellationException) throw it }.getOrNull().orEmpty()
                    } else {
                        emptyList()
                    },
                pages = listed?.pages.orEmpty(),
                hiddenRevision = listed?.hiddenRevision ?: 0,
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
        var lastAt = 0L

        // By time only: on a fast network every few hundred kilobytes would be hundreds of times a second, each a write
        // to the database that everything showing downloads reads again, and a new notification.
        suspend fun report(done: Long) {
            val now = clock()
            if (now - lastAt in 0 until REPORT_MS) return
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

    /**
     * The hidden pages changed on the server (its [revision] is another): the downloaded comics take their page lists
     * again. The pages themselves keep their numbers and files. One that cannot be asked now is asked at the next sync.
     * Every sync tells the revision, so what was done for one is kept: the manifests are not read again for it, nor is a comic
     * whose answer could not be used asked again and again.
     */
    suspend fun refreshHiddenPages(revision: Long) {
        val done = journal.cache(serverId, HIDDEN_PAGES_KEY)?.json
        if (done == revision.toString()) return
        val comics = dao.all(serverId, userId).filter { it.kind == ItemKind.Comic.wire && it.state == DownloadState.COMPLETE }
        for (row in comics) {
            val manifest = withContext(Dispatchers.IO) { DownloadManifest.read(dirOf(row.itemId)) } ?: continue
            if (manifest.hiddenRevision == revision) continue
            try {
                refreshPages(row.itemId)
            } catch (e: CancellationException) {
                throw e
            } catch (e: IOException) {
                return
            } catch (_: ApiException) {
                // Gone or not this user's any more: that is for the access check to see to.
            }
        }
        journal.putCache(JournalCacheEntity(serverId, HIDDEN_PAGES_KEY, revision.toString(), clock()))
    }

    /** A comic whose list was made before the last look at the hidden pages: the next sync looks at all of them again. */
    private suspend fun noteHiddenPages(manifest: DownloadManifest) {
        if (manifest.kind != ItemKind.Comic.wire) return
        val done = journal.cache(serverId, HIDDEN_PAGES_KEY)?.json ?: return
        if (done != manifest.hiddenRevision.toString()) journal.deleteCache(serverId, HIDDEN_PAGES_KEY)
    }

    override suspend fun refreshPages(itemId: Long): DownloadManifest? {
        if (manifest(itemId) == null) return null
        val listed = api.pages(itemId)
        return lockOf(itemId).withLock {
            withContext(Dispatchers.IO) {
                val dir = dirOf(itemId)
                val manifest = DownloadManifest.read(dir) ?: return@withContext null
                // A file that was replaced on the server has other pages than those on the phone.
                if (listed.pages.size != manifest.pages.size) return@withContext manifest
                val hidden = listed.pages.associate { it.index to it.hidden }
                manifest
                    .copy(
                        pages = manifest.pages.map { it.copy(hidden = hidden[it.index] == true) },
                        hiddenRevision = listed.hiddenRevision ?: 0,
                    ).also { it.write(dir) }
            }
        }
    }

    // ---- what is on disk ----

    /** Every file the manifest lists is there at the size the server listed (every page is there and not empty). */
    suspend fun verify(itemId: Long): Boolean = verified(itemId) != null

    /** The manifest, when all it lists is there. */
    private suspend fun verified(itemId: Long): DownloadManifest? =
        withContext(Dispatchers.IO) {
            val dir = dirOf(itemId)
            val manifest = DownloadManifest.read(dir) ?: return@withContext null
            val whole =
                if (manifest.kind == ItemKind.Comic.wire) {
                    manifest.pages.isNotEmpty() &&
                        manifest.pages.all { File(dir, DownloadLayout.pageName(it.index)).let { f -> f.isFile && f.length() > 0 } }
                } else {
                    manifest.files.isNotEmpty() && manifest.files.all { File(dir, it.name).let { f -> f.isFile && f.length() == it.size } }
                }
            manifest.takeIf { whole }
        }

    private suspend fun completeRow(itemId: Long): DownloadEntity? =
        dao.get(serverId, userId, itemId)?.takeIf { it.state == DownloadState.COMPLETE }

    override suspend fun directory(itemId: Long): File? = manifest(itemId)?.let { dirOf(itemId) }

    override suspend fun manifest(itemId: Long): DownloadManifest? {
        completeRow(itemId) ?: return null
        return verified(itemId) ?: null.also { fetchMissing(itemId) }
    }

    /**
     * A complete download whose files are not all there (the phone lost power, its storage is failing) would be called
     * downloaded for ever and never open. What is missing is fetched again; what is there stays.
     */
    private suspend fun fetchMissing(itemId: Long) =
        toTheEnd {
            if (!closed && dao.fetchAnew(serverId, userId, itemId) > 0) scheduler.schedule(serverId, userId, itemId)
        }

    override suspend fun bookFile(itemId: Long): LocalBookFile? {
        val file = manifest(itemId)?.files?.firstOrNull() ?: return null
        return LocalBookFile(File(dirOf(itemId), file.name), file.path.substringAfterLast('/'))
    }

    /** The downloaded cover of an item, if there is one. */
    fun coverFile(itemId: Long): File? = File(dirOf(itemId), DownloadLayout.COVER).takeIf { it.isFile && it.length() > 0 }

    // ---- a book from the phone becomes this download (ADR 0024) ----

    /**
     * Makes files that are already on the device the download of [manifest]'s item, without fetching the book: each of
     * [files] (source to name under the item's directory) is hard-linked into place, or copied where the system allows
     * no hard link. **The sources are not touched**: they are the caller's until this says [AdoptResult.Adopted]. The
     * row is written last, complete, once every file is there at its size, so a process that dies half way leaves no
     * download and the next call starts over.
     */
    suspend fun adopt(
        manifest: DownloadManifest,
        files: List<Pair<File, String>>,
        title: String,
        subtitle: String?,
        coverPath: String?,
        cover: File?,
    ): AdoptResult =
        toTheEnd {
            if (closed) return@toTheEnd AdoptResult.Failed
            val itemId = manifest.itemId
            // An unfinished or broken download of it makes way.
            if (dao.get(serverId, userId, itemId) != null) removeLocal(itemId)
            lockOf(itemId).withLock {
                val dir = dirOf(itemId)
                val placed =
                    try {
                        withContext(Dispatchers.IO) {
                            dir.deleteRecursively()
                            dir.mkdirs()
                            val all = files.all { (source, name) -> place(source, File(dir, name)) }
                            if (all) {
                                cover?.takeIf { it.isFile }?.let { place(it, File(dir, DownloadLayout.COVER)) }
                                manifest.write(dir)
                            }
                            all
                        }
                    } catch (_: IOException) {
                        deleteFiles(itemId)
                        return@withLock AdoptResult.Failed
                    }
                if (!placed || !verify(itemId)) {
                    deleteFiles(itemId)
                    return@withLock if (placed) AdoptResult.Failed else AdoptResult.NoSpace
                }
                val now = clock()
                val bytes = withContext(Dispatchers.IO) { DownloadLayout.sizeOf(dir) }
                dao.upsert(
                    DownloadEntity(
                        serverId,
                        userId,
                        itemId,
                        manifest.workId,
                        manifest.kind,
                        title,
                        subtitle,
                        coverPath,
                        DownloadState.COMPLETE,
                        bytes = bytes,
                        totalBytes = bytes,
                        pageWidth = manifest.pageWidth,
                        error = null,
                        createdAt = now,
                        completedAt = now,
                    ),
                )
                noteHiddenPages(manifest)
                AdoptResult.Adopted
            }
        }

    /** A hard link, else a copy. False when a copy would not leave [MIN_FREE_BYTES] free. */
    private fun place(
        from: File,
        to: File,
    ): Boolean {
        try {
            hardLink(from, to)
            return true
        } catch (_: IOException) {
            // Android's SELinux rules refuse hard links on many versions.
        } catch (_: UnsupportedOperationException) {
        } catch (_: SecurityException) {
        }
        if (usableSpace(filesDir) < from.length() + MIN_FREE_BYTES) return false
        from.copyTo(to, overwrite = true)
        return true
    }

    // ---- access and freshness ----

    /**
     * Asks about every download and removes those whose item the server no longer shows this user (404 or 403): an
     * admin changed the access, or the file left the library. A deleted book is kept instead ([lost]). Stops quietly
     * when the server cannot be reached. Returns the removed item ids.
     */
    suspend fun verifyAccess(): List<Long> {
        val gone = mutableListOf<Long>()
        for (row in dao.all(serverId, userId)) {
            try {
                api.item(row.itemId)
            } catch (e: CancellationException) {
                throw e
            } catch (e: ApiException) {
                if (e.isUnauthorized) {
                    onUnauthorized()
                    break
                }
                if (e.status == 404 || e.status == 403) gone += row.itemId
            } catch (_: IOException) {
                break
            }
        }
        return lost(gone)
    }

    /** Called when the server answered 404 or 403 for an item the app holds. */
    suspend fun onItemGone(itemId: Long) {
        lost(listOf(itemId))
    }

    /** The server says the work is gone for this user (404): the same for every download of its items. */
    suspend fun onWorkGone(workId: Long) {
        lost(dao.all(serverId, userId).filter { it.workId == workId }.map { it.itemId })
    }

    // ---- deleted books (ADR 0030) ----

    /**
     * Which of [itemIds] the server deleted; null: it could not say. A server without the route says of none, as
     * before there was deleting.
     */
    private suspend fun askDeleted(itemIds: List<Long>): Set<Long>? =
        try {
            itemIds.chunked(ASK_AT_ONCE).flatMapTo(HashSet()) { api.deletedItems(it).itemIds }
        } catch (e: CancellationException) {
            throw e
        } catch (e: ApiException) {
            if (e.isUnauthorized) onUnauthorized()
            if (e.status == 404 || e.status == 405) emptySet() else null
        } catch (_: IOException) {
            null
        } catch (_: BadResponseException) {
            null
        }

    /**
     * What happens to downloads the server does not show any more: one of a deleted book becomes a book of the phone,
     * any other goes (ADR 0015). Without an answer nothing changes. Returns the removed item ids, deleted books not
     * among them.
     */
    private suspend fun lost(itemIds: List<Long>): List<Long> {
        val rows = dao.all(serverId, userId).filter { it.itemId in itemIds }
        if (rows.isEmpty()) return emptyList()
        val deleted = askDeleted(rows.map { it.itemId }) ?: return emptyList()
        val removed = mutableListOf<Long>()
        for (row in rows) {
            if (row.itemId in deleted) {
                takeDeleted(row.itemId)
                forgetIfGone(row.itemId, row.workId)
            } else {
                removeLocal(row.itemId)
                removed += row.itemId
            }
        }
        return removed
    }

    /**
     * Asks the server which of the books on this phone it deleted, and deals with those: a complete download becomes a
     * book of the phone, an unfinished one and a copy left from opening it go. An open one waits for the next call.
     * Nothing else is touched: a book this user lost access to is not the business of this question. [only]: just
     * these items.
     */
    suspend fun checkDeleted(only: List<Long>? = null) {
        clearKept()
        val rows = dao.all(serverId, userId).associateBy { it.itemId }
        val copies = withContext(Dispatchers.IO) { copiesDir?.let(BookCache::items).orEmpty() }
        val here = rows.keys + copies
        // The other formats of those books too: the stored book goes when none is left.
        val opened = copies.toList().chunked(LibraryDao.QUERY_PART).flatMap { db.library().worksOfItems(serverId, it) }
        val works = (rows.values.map { it.workId } + opened).distinct()
        val beside = works.chunked(LibraryDao.QUERY_PART).flatMap { db.library().itemIdsOfWorks(serverId, it) }
        val ids = (only?.filter { it in here || it in beside } ?: (here + beside).distinct()).filter { it > 0 }
        if (ids.isEmpty()) return
        val deleted = askDeleted(ids) ?: return
        for (id in ids.filter { it in deleted }) {
            val row = rows[id]
            if (row != null) takeDeleted(id)
            if (id in copies && !isOpen(id)) dropCopy(id)
            forgetIfGone(id, row?.workId)
        }
    }

    /**
     * The server was restored from an older copy and may have given the ids after [known] to other books (ADR 0038): no
     * download or copy keeps one. A complete download becomes a book of the phone, as after a deletion, and is linked again
     * when the server finds its file; the others go. Returns the items whose position and marks the phone's books have now.
     * Not while one of them is open.
     */
    suspend fun leaveItemsAfter(known: Long): Set<Long> {
        val rows = dao.all(serverId, userId).filter { it.itemId > known }
        for (row in rows) {
            takeDeleted(row.itemId)
            // No room to keep it: the server's file can be downloaded again, under its id.
            if (dao.get(serverId, userId, row.itemId) != null) removeLocal(row.itemId)
        }
        val copies = withContext(Dispatchers.IO) { copiesDir?.let(BookCache::items).orEmpty() }
        for (id in copies.filter { it > known }) dropCopy(id)
        // All of them, not those of this run: one that was cut short is run again.
        return deletedCopies?.keptItems().orEmpty().filterTo(HashSet()) { it > known }
    }

    private suspend fun takeDeleted(itemId: Long) {
        val row = dao.get(serverId, userId, itemId) ?: return
        // Removal asked for by the user stands, and an unfinished download is no book yet.
        if (row.removeWhenClosed || deletedCopies == null || directory(itemId) == null) {
            if (!(row.removeWhenClosed && isOpen(itemId))) removeLocal(itemId)
            return
        }
        if (isOpen(itemId)) return
        toTheEnd {
            lockOf(itemId).withLock {
                val current = dao.get(serverId, userId, itemId) ?: return@withLock
                if (closed || !deletedCopies.keep(current, dirOf(itemId)) || isOpen(itemId)) return@withLock
                removeHeld(itemId)
            }
        }
    }

    /** Files a removal left behind when the app was killed during it, of books that are the phone's now. */
    private suspend fun clearKept() {
        for (itemId in deletedCopies?.keptItems().orEmpty()) {
            lockOf(itemId).withLock {
                if (dao.get(serverId, userId, itemId) == null) deleteFiles(itemId)
            }
        }
    }

    private suspend fun dropCopy(itemId: Long) {
        withContext(Dispatchers.IO) {
            copiesDir?.listFiles { f -> f.name.startsWith("$itemId-") }?.forEach { it.delete() }
        }
        BookCache.changed()
    }

    /** The stored server book goes once nothing of the item is left here: a download that waits keeps it. */
    private suspend fun forgetIfGone(
        itemId: Long,
        workId: Long?,
    ) {
        if (dao.get(serverId, userId, itemId) == null && !isOpen(itemId)) db.library().forgetItem(serverId, itemId, workId)
    }

    /**
     * The row goes first, so that nothing a transfer still writes to the database lands; then the transfer is stopped,
     * and the directory goes only once none writes into it (it would make the directory again).
     */
    private suspend fun removeLocal(itemId: Long) =
        toTheEnd {
            val batch = forget(itemId)
            stopTransfer(itemId)
            lockOf(itemId).withLock { deleteFiles(itemId) }
            if (batch != 0L) advance()
        }

    /** [removeLocal] for the transfer itself, which holds the item's lock. */
    private suspend fun removeHeld(itemId: Long) =
        toTheEnd {
            val batch = forget(itemId)
            deleteFiles(itemId)
            if (batch != 0L) advance()
        }

    /** Deletes the row and the job of [itemId]; returns the request it belonged to (0: none). */
    private suspend fun forget(itemId: Long): Long {
        val batch = dao.get(serverId, userId, itemId)?.batchId ?: 0
        dao.delete(serverId, userId, itemId)
        scheduler.cancel(serverId, userId, itemId)
        return batch
    }

    private suspend fun deleteFiles(itemId: Long) {
        withContext(Dispatchers.IO) { dirOf(itemId).deleteRecursively() }
        onRemoved(itemId)
    }

    /**
     * Compares the downloaded books and audiobooks with the server: a different size or a different ETag means the file
     * changed, and the download is fetched again. Returns the item ids that were queued again.
     */
    suspend fun checkForUpdates(): List<Long> {
        val stale = mutableListOf<Long>()
        val gone = mutableListOf<Long>()
        val downloaded = dao.all(serverId, userId).filter { it.state == DownloadState.COMPLETE && it.kind != ItemKind.Comic.wire }
        for (row in downloaded) {
            val manifest = manifest(row.itemId) ?: continue
            try {
                val listed = api.itemFiles(row.itemId).filter { !it.missing }.associateBy { it.id }
                var changed = manifest.files.any { f -> listed[f.fileId]?.size != (f.serverSize ?: f.size) }
                if (!changed) {
                    changed = manifest.files.any { f -> fetcher.check(api.fileUrl(f.fileId), f.etag) == false }
                }
                if (changed) stale += row.itemId
            } catch (e: CancellationException) {
                throw e
            } catch (e: ApiException) {
                if (e.status == 404 || e.status == 403) gone += row.itemId
            } catch (_: IOException) {
                break
            }
        }
        lost(gone)
        // What is open is not replaced under the reader: the next check finds it again.
        stale.removeAll { isOpen(it) }
        for (id in stale) {
            toTheEnd {
                lockOf(id).withLock {
                    if (dao.fetchAnew(serverId, userId, id) == 0) return@withLock
                    deleteFiles(id)
                    scheduler.schedule(serverId, userId, id)
                }
            }
        }
        return stale
    }

    companion object {
        /** How many items of one request for several are transferred at a time. */
        const val BULK_CONCURRENCY = 2

        /** Room left on the device after the downloads. */
        const val MIN_FREE_BYTES = 100L * 1024 * 1024
        private const val REPORT_MS = 500L

        /** In `journal_cache`: the revision of the hidden pages that every downloaded comic was looked at for. */
        private const val HIDDEN_PAGES_KEY = "hidden_pages"
        private const val ASK_AT_ONCE = 500
    }
}

/** Whether it is the phone's storage that is full, not the network, that stopped a transfer. */
internal fun Throwable.isNoSpace(): Boolean =
    generateSequence(this) { it.cause }.take(5).any { (it as? ErrnoException)?.errno == OsConstants.ENOSPC }

/** The server's code when the screens have words for it, else what it said. */
private fun ApiException.storedError(): String = code?.takeIf { serverErrorRes(it) != null } ?: message.orEmpty()
