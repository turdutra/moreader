package app.moreader.data.net

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

/**
 * What the app remembers about reaching the server (ADR 0015): after a request found it unreachable, reads fail at
 * once for a short while instead of every screen waiting for its own timeout, and [probe] asks the server again with
 * a growing pause until it answers. A network change, pull to refresh and the app coming to the front call
 * [retryNow]. Android's "connected" and "validated" flags are never what decides: only an answer of the server does.
 */
class Reachability(
    private val scope: CoroutineScope,
    /** Asks the server something small; true when it answered as our server. */
    private val probe: suspend () -> Boolean,
    private val failFastMs: Long = FAIL_FAST_MS,
    private val delaysMs: List<Long> = PROBE_DELAYS_MS,
    private val clock: () -> Long = System::currentTimeMillis,
) {
    private val _online = MutableStateFlow(true)

    /** False from a failed request until the server answers again. */
    val online: StateFlow<Boolean> = _online

    private val _recoveries = MutableStateFlow(0)

    /** Counts the returns of the server: what shows cached data loads again when this grows. */
    val recoveries: StateFlow<Int> = _recoveries

    @Volatile
    private var failFastUntil = 0L
    private val wake = Channel<Unit>(Channel.CONFLATED)
    private var loop: Job? = null

    /** A request should not even try: the server was unreachable a moment ago. */
    fun failsFast(): Boolean = !_online.value && clock() < failFastUntil

    @Synchronized
    fun reached() {
        failFastUntil = 0
        if (!_online.value) {
            _online.value = true
            _recoveries.update { it + 1 }
            wake.trySend(Unit)
        }
    }

    @Synchronized
    fun failed() {
        failFastUntil = clock() + failFastMs
        _online.value = false
        if (loop?.isActive != true) loop = scope.launch { probeUntilBack() }
    }

    /** Something changed (network, pull to refresh, app start): the next request tries, and the probe runs now. */
    fun retryNow() {
        failFastUntil = 0
        if (!_online.value) wake.trySend(Unit)
    }

    /** Another account or a sign-out: nothing is known. */
    @Synchronized
    fun reset() {
        loop?.cancel()
        loop = null
        failFastUntil = 0
        _online.value = true
    }

    private suspend fun probeUntilBack() {
        var attempt = 0
        while (!_online.value) {
            val woken = withTimeoutOrNull(delaysMs[minOf(attempt, delaysMs.lastIndex)]) { wake.receive() } != null
            if (_online.value) break
            attempt = if (woken) 0 else attempt + 1
            val answered =
                try {
                    probe()
                } catch (e: CancellationException) {
                    throw e
                } catch (_: Exception) {
                    false
                }
            if (answered) reached()
        }
    }

    companion object {
        const val FAIL_FAST_MS = 10_000L
        val PROBE_DELAYS_MS = listOf(2_000L, 4_000L, 8_000L, 15_000L, 30_000L, 60_000L)
    }
}
