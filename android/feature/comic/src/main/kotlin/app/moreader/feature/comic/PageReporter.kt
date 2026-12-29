package app.moreader.feature.comic

import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.platform.LocalLifecycleOwner
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/**
 * Debounces the reader's page changes into progress saves: while the reader turns pages quickly
 * only the last position is sent, [delayMs] after the last change. [flush] sends a pending one
 * now: call it when the screen pauses or closes so the last page is not lost.
 *
 * Not thread-safe: use it from the main thread, like the reader's callbacks.
 */
class PageReporter(
    private val scope: CoroutineScope,
    private val delayMs: Long = DEFAULT_DELAY_MS,
    private val send: (page: Int, pages: Int) -> Unit,
) {
    private var pending: Pair<Int, Int>? = null
    private var timer: Job? = null
    private var lastSent: Pair<Int, Int>? = null

    /** A new position (page is 1-based, as in the locator). Restarts the countdown. */
    fun report(page: Int, pages: Int) {
        val position = page to pages
        timer?.cancel()
        timer = null
        if (position == lastSent) {
            pending = null
            return
        }
        pending = position
        timer =
            scope.launch {
                delay(delayMs)
                timer = null
                sendPending()
            }
    }

    /** Sends the pending position now, if there is one. */
    fun flush() {
        timer?.cancel()
        timer = null
        sendPending()
    }

    /** Drops the pending position without sending it. */
    fun cancel() {
        timer?.cancel()
        timer = null
        pending = null
    }

    private fun sendPending() {
        val position = pending ?: return
        pending = null
        lastSent = position
        send(position.first, position.second)
    }

    companion object {
        const val DEFAULT_DELAY_MS = 2_000L
    }
}

/**
 * A [PageReporter] tied to the composition: it flushes when the host screen pauses (onPause) and
 * when this leaves the composition, so a quick exit still saves the last page. [onLeave] is called after both.
 */
@Composable
fun rememberPageReporter(
    delayMs: Long = PageReporter.DEFAULT_DELAY_MS,
    onLeave: () -> Unit = {},
    send: (page: Int, pages: Int) -> Unit,
): PageReporter {
    val scope = rememberCoroutineScope()
    val latestSend by rememberUpdatedState(send)
    val latestLeave by rememberUpdatedState(onLeave)
    val reporter = remember(scope, delayMs) { PageReporter(scope, delayMs) { page, pages -> latestSend(page, pages) } }
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    DisposableEffect(lifecycle, reporter) {
        val observer =
            LifecycleEventObserver { _, event ->
                if (event == Lifecycle.Event.ON_PAUSE) {
                    reporter.flush()
                    latestLeave()
                }
            }
        lifecycle.addObserver(observer)
        onDispose {
            lifecycle.removeObserver(observer)
            reporter.flush()
            latestLeave()
        }
    }
    return reporter
}
