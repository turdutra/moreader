package app.moreader.audio

import app.moreader.data.api.ProgressInfoDto
import app.moreader.data.api.PutProgressRequestDto
import app.moreader.data.api.PutProgressResult
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

/** Where a position is stored (the API, or a fake in tests). */
fun interface ProgressSink {
    suspend fun put(body: PutProgressRequestDto): PutProgressResult
}

/**
 * Saves the position of one item without flooding whoever stores it: at most one `put` per [intervalMs]
 * (15 seconds for audio) while positions keep coming, and at once on [flush] (pause, stop, leaving
 * the screen). Only the latest position matters, so a waiting one is replaced, never queued. The app's store keeps
 * most of them on the phone for a while before it tells the server ([settle]).
 *
 * - `409` (another device is further): the server's row is reported to [onStale] and the position is
 *   not sent again, the newer one on the server wins.
 * - A network error or 5xx keeps the position pending and retries after [retryMs] (or on the next
 *   [offer] or [flush]).
 * - A 4xx other than 408/429 drops the position: retrying the same body cannot help.
 */
class ProgressSaver(
    private val scope: CoroutineScope,
    private val sink: ProgressSink,
    private val intervalMs: Long = DEFAULT_INTERVAL_MS,
    private val retryMs: Long = DEFAULT_INTERVAL_MS,
    private val clock: () -> Long = System::currentTimeMillis,
    private val onStale: (ProgressInfoDto) -> Unit = {},
    /** Sends what the store has not sent yet ([app.moreader.data.sync.ProgressStore.settle]); null: nothing. */
    private val settle: suspend () -> PutProgressResult? = { null },
) {
    private var pending: PutProgressRequestDto? = null
    private var lastSentAt: Long? = null
    private var timer: Job? = null
    private val sending = Mutex()

    /** The latest position. Sent now if the last send was long enough ago, else when the interval is over. */
    fun offer(body: PutProgressRequestDto) {
        pending = body
        if (timer?.isActive == true) return
        val wait = lastSentAt?.let { (it + intervalMs - clock()).coerceAtLeast(0) } ?: 0
        schedule(wait)
    }

    /** Sends the waiting position now, and what was stored without being sent (nothing if there is neither). */
    suspend fun flush() {
        timer?.cancel()
        timer = null
        sendPending()
        sending.withLock {
            try {
                (settle() as? PutProgressResult.Stale)?.let { onStale(it.current) }
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                // Refused for good: the next position is another try.
            }
        }
    }

    private fun schedule(waitMs: Long) {
        timer =
            scope.launch {
                if (waitMs > 0) delay(waitMs)
                timer = null
                sendPending()
            }
    }

    private suspend fun sendPending() {
        sending.withLock {
            val body = pending ?: return
            pending = null
            lastSentAt = clock()
            try {
                when (val result = sink.put(body)) {
                    is PutProgressResult.Saved -> Unit
                    is PutProgressResult.Stale -> onStale(result.current)
                }
            } catch (e: CancellationException) {
                if (pending == null) pending = body
                throw e
            } catch (e: app.moreader.data.api.ApiException) {
                if (e.status in 400..499 && e.status != 408 && e.status != 429) return
                retryLater(body)
            } catch (_: Exception) {
                retryLater(body)
            }
        }
    }

    private fun retryLater(body: PutProgressRequestDto) {
        // A newer position that arrived while sending replaces this one.
        if (pending == null) pending = body
        if (timer?.isActive != true) schedule(retryMs)
    }

    companion object {
        const val DEFAULT_INTERVAL_MS = 15_000L
    }
}
