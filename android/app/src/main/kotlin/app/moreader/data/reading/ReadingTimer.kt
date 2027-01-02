package app.moreader.data.reading

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

private const val TICK_MS = 15_000L

/**
 * The reading timer of one open book: [ReadingTracker] with a tick for the minute, the pace it learns, and where the
 * chunks go. Main thread only. [scope] is the screen's: the tick runs only while a page is timed.
 */
class ReadingTimer(
    private val kind: String,
    private val paces: PaceStore,
    private val send: (ReadingChunk) -> Unit,
    private val clock: () -> Long = System::currentTimeMillis,
) {
    private val learned = MutableStateFlow(medianPace(paces.samples(kind)))

    /** Seconds per page, null until enough pages were turned. */
    val perPage: StateFlow<Double?> = learned.asStateFlow()

    private val tracker =
        ReadingTracker(
            onSample = {
                paces.add(kind, it)
                learned.value = medianPace(paces.samples(kind))
            },
        )
    private var ticking: Job? = null
    private var speaks = false
    private var hidden = false

    fun page(
        scope: CoroutineScope,
        page: TrackedPage,
        turned: Boolean,
    ) {
        take(tracker.shown(clock(), page, turned))
        tick(scope)
    }

    fun leave() {
        stopTicking()
        take(tracker.leave(clock()))
    }

    fun hide() {
        hidden = true
        if (!speaks) stopTicking()
        take(tracker.hide(clock()))
    }

    fun show(scope: CoroutineScope) {
        hidden = false
        tracker.unhide(clock())
        tick(scope)
    }

    fun speaking(
        scope: CoroutineScope,
        on: Boolean,
    ) {
        if (on == speaks) return
        speaks = on
        take(tracker.speaking(clock(), on))
        if (on) {
            tick(scope)
        } else if (hidden) {
            stopTicking()
        }
    }

    private fun tick(scope: CoroutineScope) {
        if (ticking?.isActive == true) return
        ticking =
            scope.launch {
                while (true) {
                    delay(TICK_MS)
                    take(tracker.tick(clock()))
                }
            }
    }

    private fun stopTicking() {
        ticking?.cancel()
        ticking = null
    }

    private fun take(chunk: ReadingChunk?) {
        chunk?.let(send)
    }
}
