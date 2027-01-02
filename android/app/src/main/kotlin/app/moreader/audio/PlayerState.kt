package app.moreader.audio

import app.moreader.data.instep.InStepOffer
import app.moreader.data.repo.LoadError
import kotlinx.coroutines.flow.StateFlow

enum class PlayerStatus { Idle, Loading, Ready, Error }

/** One entry of "Where I was". */
data class PlayMark(
    val positionS: Double,
    val jump: Boolean,
    /** Unix milliseconds. */
    val at: Long,
)

/** What the mini player and the player screen show. The position is on the whole-book timeline. */
data class PlayerUiState(
    val itemId: Long? = null,
    val workId: Long? = null,
    val title: String = "",
    val authors: String = "",
    val coverUrl: String? = null,
    val status: PlayerStatus = PlayerStatus.Idle,
    val playing: Boolean = false,
    val buffering: Boolean = false,
    val positionS: Double = 0.0,
    val totalS: Double = 0.0,
    val speed: Float = 1f,
    val chapters: List<Chapter> = emptyList(),
    val chapterIndex: Int = -1,
    val sleep: SleepTimer? = null,
    val sleepRemainingMs: Long? = null,
    val skipBackS: Int = 15,
    val skipForwardS: Int = 30,
    val skipSilence: Boolean = false,
    val louder: Boolean = false,
    val rewindAfterPause: Boolean = true,
    val chapterButtons: Boolean = false,
    /** After a jump: where the listener was, offered as "Back to ...". */
    val undoS: Double? = null,
    /** "Where I was": the newest jumps and pauses of the book, newest first. */
    val marks: List<PlayMark> = emptyList(),
    /** The server holds a newer position (another device listened further): where it is, in seconds. */
    val serverPositionS: Double? = null,
    /** Where reading got to, offered until it is answered or the listener moves (ADR 0040). */
    val inStep: InStepOffer? = null,
    /**
     * Visiting a moment of the Journal: where the listener really is. While set, no position is saved, until they say
     * "Continue from here" or go back.
     */
    val visitReturnS: Double? = null,
    val error: LoadError? = null,
) {
    val active: Boolean get() = itemId != null && status != PlayerStatus.Idle
    val chapterTitle: String? get() = chapters.getOrNull(chapterIndex)?.title
}

/** What the UI can ask of the player. The real one is [PlaybackManager]; tests use a fake. */
interface PlaybackPort {
    val state: StateFlow<PlayerUiState>

    /** Opens [itemId] (resuming from the server position) and starts it when [play]. */
    fun open(
        itemId: Long,
        play: Boolean = true,
        /** A moment of the Journal: start here as a visit, instead of where the listener was. */
        startAtS: Double? = null,
        /** How long the moment is: playing stops there. */
        spanS: Double? = null,
    )

    /** "You read on, to about here": go there. */
    fun acceptInStep() {}

    /** No: not offered again until the other place moves. */
    fun dismissInStep() {}

    /** Plays [itemId] from [positionS], a place the listener chose (from the ebook's page, ADR 0040). */
    fun playFrom(
        itemId: Long,
        positionS: Double,
    ) {}

    /** Where playing is this instant; the state follows it a little behind. */
    fun positionNow(): Double = state.value.positionS

    fun play()

    fun pause()

    fun toggle()

    fun seekTo(positionS: Double)

    fun skipBack()

    fun skipForward()

    fun previousChapter()

    fun nextChapter()

    fun goToChapter(index: Int)

    fun setSpeed(speed: Float)

    fun setSkipSilence(on: Boolean) {}

    fun setLouder(on: Boolean) {}

    fun setRewindAfterPause(on: Boolean) {}

    fun setChapterButtons(on: Boolean) {}

    /** Back to where the listener was before the last jump. */
    fun undoJump() {}

    fun startSleep(spec: SleepSpec)

    fun cancelSleep()

    /** Another device was further: go to its position. */
    fun acceptServerPosition()

    fun dismissServerPosition()

    /** Ends a visit: back to where the listener was. */
    fun returnToPlace() {}

    /** Ends a visit: what is playing now is where the listener is. */
    fun continueFromHere() {}

    /** The file of the loaded book that plays at [positionS] (for a bookmark), or null. */
    fun fileIdAt(positionS: Double): Long? = null

    fun setSkipSeconds(
        back: Int,
        forward: Int,
    )

    /** Stops, saves and hides the player. */
    fun close()
}

object PlayerChoices {
    val SPEEDS = listOf(0.75f, 1f, 1.25f, 1.5f, 1.75f, 2f, 2.25f, 2.5f)
    val SKIP_BACK = listOf(10, 15, 30)
    val SKIP_FORWARD = listOf(15, 30, 45, 60)
    const val DEFAULT_BACK = 15
    const val DEFAULT_FORWARD = 30
}
