package app.moreader.work

import android.app.Notification
import android.util.Log
import app.moreader.data.download.BatchProgress
import app.moreader.data.download.DownloadManager
import app.moreader.data.download.DownloadRunner
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Job
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger

/** Which request for several items a job transfers. */
data class BatchSpec(
    val serverId: Long,
    val userId: Long,
    val batchId: Long,
)

/**
 * Transfers everything of one request that its user-initiated job owns: [DownloadManager.BULK_CONCURRENCY] items at a
 * time, taken in reading order, each through [ItemTransfer].
 */
class BatchTransfer(
    private val environment: DownloadEnvironment,
) {
    /** Returns true when the job should be run again later (something is left that failed). */
    suspend fun run(
        spec: BatchSpec,
        onProgress: suspend (BatchProgress) -> Unit = {},
    ): Boolean {
        val downloads = environment.downloads(spec.serverId, spec.userId) ?: return false
        if (!environment.network.allows(environment.wifiOnly())) {
            // Waiting for Wi-Fi is WorkManager's part: it has the callbacks and the periodic re-check.
            downloads.releaseBatch(spec.batchId)
            return false
        }
        val transfer = ItemTransfer(environment)
        val queue = Mutex()
        val taken = mutableSetOf<Long>()
        val failuresInARow = AtomicInteger()
        val noWifi = AtomicBoolean()

        suspend fun report() = onProgress(downloads.batchProgress(spec.batchId))

        report()
        coroutineScope {
            val workers = mutableListOf<Job>()
            repeat(DownloadManager.BULK_CONCURRENCY) {
                workers +=
                    launch(start = CoroutineStart.LAZY) {
                        while (!noWifi.get()) {
                            // Several failures in a row. A server that is down fails everything: stop asking and let
                            // the job's backoff wait. If it answers, the items are at fault: go on to the next ones.
                            if (failuresInARow.get() >= MAX_FAILURES_IN_A_ROW) {
                                if (!downloads.serverAnswers()) break
                                failuresInARow.set(0)
                            }
                            val next =
                                queue.withLock {
                                    downloads.jobRows(spec.batchId).firstOrNull { it.itemId !in taken }?.also { taken += it.itemId }
                                } ?: break
                            val outcome =
                                whileOwned(downloads, next.itemId) {
                                    transfer.run(downloads, spec.serverId, spec.userId, next.itemId) { _, _ -> report() }
                                }
                            when (outcome) {
                                TransferOutcome.Retry -> {
                                    failuresInARow.incrementAndGet()
                                }

                                TransferOutcome.WaitForWifi -> {
                                    noWifi.set(true)
                                    val self = currentCoroutineContext()[Job]
                                    workers.filter { it !== self }.forEach { it.cancel() }
                                }

                                TransferOutcome.Done, TransferOutcome.GaveUp, null -> {
                                    failuresInARow.set(0)
                                }
                            }
                            report()
                        }
                    }
            }
            workers.forEach { it.start() }
        }
        if (noWifi.get()) {
            downloads.releaseBatch(spec.batchId)
            return false
        }
        return downloads.jobRows(spec.batchId).isNotEmpty()
    }

    /** Runs [block], and stops it when the item is deleted or is no longer this job's (null then). */
    private suspend fun whileOwned(
        downloads: DownloadManager,
        itemId: Long,
        block: suspend () -> TransferOutcome,
    ): TransferOutcome? =
        coroutineScope {
            var lost = false
            val work = async { block() }
            val watcher =
                launch {
                    downloads.observe(itemId).first { it == null || it.runner != DownloadRunner.JOB }
                    lost = true
                    work.cancel()
                }
            try {
                work.await()
            } catch (e: CancellationException) {
                if (!lost) throw e
                null
            } finally {
                watcher.cancel()
            }
        }

    private companion object {
        const val MAX_FAILURES_IN_A_ROW = 3
    }
}

/**
 * What [TransferJobService] does for each job, apart from talking to the system: the notification at once, the
 * transfer in the background, and whether to run again.
 */
class TransferJobs(
    private val environment: DownloadEnvironment,
    private val notifications: DownloadNotifications,
    private val scope: CoroutineScope,
) {
    private val running = ConcurrentHashMap<Int, Job>()

    fun start(
        jobId: Int,
        spec: BatchSpec,
        notify: (Notification) -> Unit,
        finished: (again: Boolean) -> Unit,
    ) {
        // Android wants it within seconds of onStartJob: before anything that suspends.
        notify(notifications.batch(null))
        val job =
            scope.launch(start = CoroutineStart.LAZY) {
                val again =
                    try {
                        BatchTransfer(environment).run(spec) { notify(notifications.batch(it)) }
                    } catch (e: CancellationException) {
                        throw e
                    } catch (e: Exception) {
                        Log.w(TAG, "Transfer job $jobId failed", e)
                        true
                    }
                finished(again)
            }
        running.put(jobId, job)?.cancel()
        job.start()
    }

    /** The system stops the job: what is on disk stays and the items are queued again. */
    fun stop(jobId: Int) {
        running.remove(jobId)?.cancel()
    }

    private companion object {
        const val TAG = "moreader.download"
    }
}
