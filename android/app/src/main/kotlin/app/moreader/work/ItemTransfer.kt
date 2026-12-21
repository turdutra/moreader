package app.moreader.work

import app.moreader.data.download.DownloadManager
import app.moreader.data.download.RunResult
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.launch

/** How one run of one item ended, for whichever job ran it. */
enum class TransferOutcome {
    /** Nothing left to do for it: complete, deleted, not allowed any more, or failed for good. */
    Done,

    /** "Wi-Fi only" does not allow the network: it waits, without using up an attempt. */
    WaitForWifi,

    /** A real failure: try again later. */
    Retry,

    /** Too many real failures: the download is now marked as failed. */
    GaveUp,
}

/**
 * The run of one item as both the WorkManager job ([DownloadWorker]) and the user-initiated job ([BatchTransfer]) do
 * it: the Wi-Fi rule before and while the bytes arrive, the download itself ([DownloadManager.run]) and the count of
 * real failures.
 */
class ItemTransfer(
    private val environment: DownloadEnvironment,
) {
    suspend fun run(
        downloads: DownloadManager,
        serverId: Long,
        userId: Long,
        itemId: Long,
        onProgress: suspend (bytes: Long, total: Long) -> Unit = { _, _ -> },
    ): TransferOutcome {
        val wifiOnly = environment.wifiOnly()
        if (!environment.network.allows(wifiOnly)) return TransferOutcome.WaitForWifi
        val result = runWhileAllowed(downloads, itemId, wifiOnly, onProgress) ?: return TransferOutcome.WaitForWifi
        val key = WorkDownloadScheduler.name(serverId, userId, itemId)
        return when (result) {
            RunResult.Complete, RunResult.AccessLost, RunResult.Gone, is RunResult.Failed -> {
                environment.failures.clear(key)
                TransferOutcome.Done
            }

            is RunResult.Retry -> {
                when {
                    // The transfer broke because Wi-Fi went away: that is waiting, not failing.
                    !environment.network.allows(wifiOnly) -> {
                        TransferOutcome.WaitForWifi
                    }

                    environment.failures.add(key) >= MAX_FAILURES -> {
                        environment.failures.clear(key)
                        downloads.giveUp(itemId)
                        TransferOutcome.GaveUp
                    }

                    else -> {
                        TransferOutcome.Retry
                    }
                }
            }
        }
    }

    /** Runs the download and cancels it when the network stops being allowed (null then). */
    private suspend fun runWhileAllowed(
        downloads: DownloadManager,
        itemId: Long,
        wifiOnly: Boolean,
        onProgress: suspend (Long, Long) -> Unit,
    ): RunResult? =
        coroutineScope {
            var blocked = false
            val download =
                async {
                    onProgress(0, 0)
                    downloads.run(itemId) { bytes, total ->
                        // The VPN can move to mobile data without breaking the connection: look while bytes arrive.
                        if (!environment.network.allows(wifiOnly)) {
                            blocked = true
                            throw CancellationException("Wi-Fi only")
                        }
                        onProgress(bytes, total)
                    }
                }
            val watcher =
                if (wifiOnly) {
                    launch {
                        environment.network.changes().collect {
                            if (!environment.network.allows(true)) {
                                blocked = true
                                download.cancel()
                            }
                        }
                    }
                } else {
                    null
                }
            try {
                download.await()
            } catch (e: CancellationException) {
                if (!blocked) throw e
                null
            } finally {
                watcher?.cancel()
            }
        }

    companion object {
        const val MAX_FAILURES = 8
    }
}
