package app.moreader.feature.reader

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/**
 * Turns the reader's stream of positions into few saves: [report] remembers the latest value and
 * sends it [delayMs] after the reader stopped moving, but no later than [maxWaitMs] after the first
 * unsent change (so a long read is still saved). [flush] sends it now: call it when the screen
 * pauses or closes. A value equal to the last one saved is not sent again. A failed send keeps the
 * value waiting: the next [report] or [flush] tries again (there is no timer, so a phone that is
 * offline is not woken up for it).
 *
 * The send is `suspend` and may take time; only one runs at a time, and a newer position that
 * arrives meanwhile waits for the next round. Not thread-safe: call it from the main thread.
 */
class ProgressSaver<T : Any>(
    private val scope: CoroutineScope,
    private val delayMs: Long = DEFAULT_DELAY_MS,
    private val maxWaitMs: Long = DEFAULT_MAX_WAIT_MS,
    private val now: () -> Long = System::currentTimeMillis,
    /** Sends one value; false (or an exception) means it was not saved and is kept for the next try. */
    private val send: suspend (T) -> Boolean,
) {
    private var pending: T? = null
    private var lastSent: T? = null
    private var firstChangeAt = 0L
    private var timer: Job? = null
    private var inFlight: Job? = null

    fun report(value: T) {
        if (value == lastSent && pending == null) return
        if (pending == null) firstChangeAt = now()
        pending = value
        timer?.cancel()
        val wait = (firstChangeAt + maxWaitMs - now()).coerceIn(0L, delayMs)
        timer =
            scope.launch {
                delay(wait)
                timer = null
                dispatch()
            }
    }

    /** Sends the waiting position now, if there is one. The job ends when nothing is being sent any more. */
    fun flush(): Job? {
        timer?.cancel()
        timer = null
        return dispatch()
    }

    /** Forgets the waiting position without sending it. */
    fun cancel() {
        timer?.cancel()
        timer = null
        pending = null
    }

    private fun dispatch(): Job? {
        val running = inFlight?.takeIf { it.isActive }
        if (running != null) {
            // One save at a time: send the waiting one as soon as the running one is done.
            return scope
                .launch {
                    running.join()
                    timer = null
                    dispatch()?.join()
                }.also { timer = it }
        }
        val value = pending ?: return null
        pending = null
        return scope
            .launch {
                val saved =
                    try {
                        send(value)
                    } catch (e: CancellationException) {
                        throw e
                    } catch (_: Exception) {
                        false
                    }
                if (saved) {
                    lastSent = value
                } else if (pending == null) {
                    pending = value
                }
            }.also { inFlight = it }
    }

    companion object {
        const val DEFAULT_DELAY_MS = 5_000L
        const val DEFAULT_MAX_WAIT_MS = 30_000L
    }
}
