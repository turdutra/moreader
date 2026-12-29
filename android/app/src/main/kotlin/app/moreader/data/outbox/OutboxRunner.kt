package app.moreader.data.outbox

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withTimeoutOrNull
import java.util.concurrent.atomic.AtomicBoolean

/**
 * Drives the [Outbox] in the background for the whole app: it sends what is due, sleeps until the earliest
 * retry (the backoff of the row that failed) and wakes on [kick] (a row was queued, the network came back,
 * somebody signed in). One loop, so two drains never run at once.
 */
class OutboxRunner(
    private val outbox: Outbox,
    private val scope: CoroutineScope,
    /** The login whose rows may go out now (with its token), or null when nobody is signed in. */
    private val target: () -> OutboxTarget?,
    private val clock: () -> Long = System::currentTimeMillis,
) {
    private val wake = Channel<Unit>(Channel.CONFLATED)
    private val forceNext = AtomicBoolean(false)
    private val running = Mutex()
    private var loop: Job? = null
    private var later: Job? = null

    /** Starts the loop (once). */
    fun start() {
        if (loop?.isActive == true) return
        loop =
            scope.launch {
                while (true) {
                    val result =
                        try {
                            drainNow(forceNext.getAndSet(false))
                        } catch (e: CancellationException) {
                            throw e
                        } catch (_: Exception) {
                            null
                        }
                    val next = result?.nextAttemptAt
                    if (next == null) {
                        // Nothing waits (or the database failed): a kick is what wakes us, with a slow safety net.
                        withTimeoutOrNull(SAFETY_NET_MS) { wake.receive() }
                    } else {
                        withTimeoutOrNull((next - clock()).coerceAtLeast(MIN_SLEEP_MS)) { wake.receive() }
                    }
                }
            }
    }

    /** Something changed: look at the queue again. [ignoreBackoff] after the network came back or at sign-in. */
    fun kick(ignoreBackoff: Boolean = false) {
        if (ignoreBackoff) forceNext.set(true)
        wake.trySend(Unit)
    }

    /** [kick] in [delayMs], instead of the one asked for before. A phone that sleeps is not woken for it. */
    @Synchronized
    fun kickIn(delayMs: Long) {
        later?.cancel()
        later =
            scope.launch {
                delay(delayMs)
                kick()
            }
    }

    /**
     * Sends what can go out now and returns the result (null: nobody is signed in). Used by the loop and by
     * sign-out, which wants the last rows sent before the token goes.
     */
    suspend fun drainNow(ignoreBackoff: Boolean = true): DrainResult? =
        running.withLock {
            val current = target() ?: return@withLock null
            outbox.drain(current, ignoreBackoff)
        }

    private companion object {
        const val SAFETY_NET_MS = 30L * 60 * 1000
        const val MIN_SLEEP_MS = 1_000L
    }
}
