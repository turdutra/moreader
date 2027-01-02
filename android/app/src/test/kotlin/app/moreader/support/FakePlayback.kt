package app.moreader.support

import app.moreader.audio.PlaybackPort
import app.moreader.audio.PlayerStatus
import app.moreader.audio.PlayerUiState
import app.moreader.audio.SleepSpec
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow

/** A player that only records what the UI asked of it. */
class FakePlayback(
    initial: PlayerUiState = PlayerUiState(),
) : PlaybackPort {
    val mutable = MutableStateFlow(initial)
    override val state: StateFlow<PlayerUiState> = mutable
    val calls = mutableListOf<String>()

    /** How often somebody asked where playing is. */
    var looks = 0

    /** Where playing is at this moment, when it goes on by itself. */
    var clock: (() -> Double)? = null

    override fun positionNow(): Double {
        looks++
        return clock?.invoke() ?: state.value.positionS
    }

    /** Where the last open asked to start (a moment of the Journal). */
    var startedAt: Double? = null

    override fun open(
        itemId: Long,
        play: Boolean,
        startAtS: Double?,
        spanS: Double?,
    ) {
        startedAt = startAtS
        calls += "open $itemId $play"
    }

    override fun playFrom(
        itemId: Long,
        positionS: Double,
    ) {
        calls += "playFrom $itemId $positionS"
        // As the real player: the book is said to be on its way at once.
        if (mutable.value.itemId != itemId) mutable.value = PlayerUiState(itemId = itemId, status = PlayerStatus.Loading)
    }

    override fun play() {
        calls += "play"
    }

    override fun pause() {
        calls += "pause"
    }

    override fun toggle() {
        calls += "toggle"
    }

    override fun seekTo(positionS: Double) {
        calls += "seek $positionS"
    }

    override fun skipBack() {
        calls += "skipBack"
    }

    override fun skipForward() {
        calls += "skipForward"
    }

    override fun previousChapter() {
        calls += "previousChapter"
    }

    override fun nextChapter() {
        calls += "nextChapter"
    }

    override fun goToChapter(index: Int) {
        calls += "chapter $index"
    }

    override fun setSpeed(speed: Float) {
        calls += "speed $speed"
    }

    override fun startSleep(spec: SleepSpec) {
        calls += "sleep $spec"
    }

    override fun cancelSleep() {
        calls += "sleepOff"
    }

    override fun acceptServerPosition() {
        calls += "acceptServer"
    }

    override fun dismissServerPosition() {
        calls += "dismissServer"
    }

    override fun setSkipSeconds(
        back: Int,
        forward: Int,
    ) {
        calls += "skip $back $forward"
    }

    override fun close() {
        calls += "close"
    }
}
