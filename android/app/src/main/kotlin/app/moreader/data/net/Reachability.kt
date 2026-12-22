package app.moreader.data.net

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import java.net.UnknownHostException
import java.security.cert.CertificateException
import javax.net.ssl.SSLPeerUnverifiedException

/** Reasons for "unreachable" that the user can act on. */
enum class ServerProblem {
    /** The server's TLS certificate isn't trusted. */
    Certificate,

    /** The server's name does not exist, while other names do. */
    UnknownHost,
}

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
    /** A return must last this long before the screens load again. */
    private val settleMs: Long = SETTLE_MS,
    /** Whether some other name still resolves: then an unknown server name is about the address, not the network. */
    private val otherNamesResolve: suspend () -> Boolean = { false },
    /** How long [awaitRetry] pauses, attempt by attempt. */
    private val retryPausesMs: List<Long> = RETRY_PAUSES_MS,
) {
    private val _online = MutableStateFlow(true)

    /** False from a failed request until the server answers again. */
    val online: StateFlow<Boolean> = _online

    private val _recoveries = MutableStateFlow(0)

    /** Counts the returns of the server: what shows cached data loads again when this grows. */
    val recoveries: StateFlow<Int> = _recoveries

    private val _problem = MutableStateFlow<ServerProblem?>(null)

    /** Why it is unreachable, when that is worth its own words. */
    val problem: StateFlow<ServerProblem?> = _problem

    private var cause: Throwable? = null
    private var unknownHostRuns = 0
    private var confirming: Job? = null
    private var settling: Job? = null

    @Volatile
    private var failFastUntil = 0L
    private val wake = Channel<Unit>(Channel.CONFLATED)
    private var loop: Job? = null

    /**
     * After a request failed: returns when the server comes back (a [recoveries] count other than [seen], read before
     * the request) or after a pause that grows with [attempt]. A return is only counted after the server was known to be
     * away: when just that one request failed, or the server was back before `/info` was asked, nothing announces it.
     *
     * True when the server came back: then count the attempts from 0 again. On a network that comes and goes the pauses
     * would grow with every return, and the last one, after which nothing is announced, would be the longest.
     */
    suspend fun awaitRetry(
        seen: Int,
        attempt: Int,
    ): Boolean =
        withTimeoutOrNull(retryPausesMs[minOf(attempt, retryPausesMs.lastIndex)]) { recoveries.first { it != seen } } != null

    /** A request should not even try: the server was unreachable a moment ago. */
    fun failsFast(): Boolean = !_online.value && clock() < failFastUntil

    @Synchronized
    fun reached() {
        failFastUntil = 0
        cause = null
        unknownHostRuns = 0
        _problem.value = null
        if (!_online.value) {
            _online.value = true
            wake.trySend(Unit)
            settling?.cancel()
            settling =
                scope.launch {
                    delay(settleMs)
                    _recoveries.update { it + 1 }
                }
        }
    }

    /**
     * A request failed. One slow or odd endpoint does not make the server unreachable: `/info` is asked, and only
     * its failure does. [why] is what the request met.
     */
    @Synchronized
    fun suspect(why: Throwable) {
        cause = why
        if (!_online.value || confirming?.isActive == true) return
        confirming =
            scope.launch {
                if (ask()) reached() else failed()
            }
    }

    @Synchronized
    private fun failed() {
        settling?.cancel()
        failFastUntil = clock() + failFastMs
        _online.value = false
        if (loop?.isActive != true) loop = scope.launch { probeUntilBack() }
    }

    private suspend fun ask(): Boolean =
        try {
            probe()
        } catch (e: CancellationException) {
            throw e
        } catch (_: Exception) {
            false
        }

    /** A certificate is wrong at once; an unknown name only when it persists and other names still resolve. */
    private suspend fun explain() {
        val why = cause ?: return
        val causes = generateSequence(why) { it.cause }.take(CAUSE_DEPTH).toList()
        val problem =
            when {
                causes.any { it is CertificateException || it is SSLPeerUnverifiedException } -> {
                    ServerProblem.Certificate
                }

                causes.any { it is UnknownHostException } -> {
                    ServerProblem.UnknownHost.takeIf { ++unknownHostRuns >= 2 && otherNamesResolve() }
                }

                else -> {
                    null
                }
            }
        if (!_online.value) _problem.value = problem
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
        confirming?.cancel()
        settling?.cancel()
        cause = null
        unknownHostRuns = 0
        _problem.value = null
        failFastUntil = 0
        _online.value = true
    }

    /**
     * Whether the probing may end. Decided together with [failed]: a failure while the loop is ending would otherwise
     * find it still active, start none, and nothing would ask the server any more.
     */
    @Synchronized
    private fun isBack(): Boolean {
        if (_online.value) loop = null
        return _online.value
    }

    private suspend fun probeUntilBack() {
        var attempt = 0
        explain()
        while (!isBack()) {
            val woken = withTimeoutOrNull(delaysMs[minOf(attempt, delaysMs.lastIndex)]) { wake.receive() } != null
            if (isBack()) return
            attempt = if (woken) 0 else attempt + 1
            if (ask()) reached() else explain()
        }
    }

    companion object {
        const val FAIL_FAST_MS = 10_000L
        const val SETTLE_MS = 1_000L
        private const val CAUSE_DEPTH = 8
        val RETRY_PAUSES_MS = listOf(3_000L, 10_000L, 30_000L, 60_000L)
        val PROBE_DELAYS_MS = listOf(2_000L, 4_000L, 8_000L, 15_000L, 30_000L, 60_000L)
    }
}
