package app.moreader.feature.reader

import app.moreader.feature.reader.locator.BookPosition
import kotlinx.coroutines.flow.StateFlow

/** The sentence the audiobook speaks (ADR 0040, level 2), as the page is marked. */
data class VoiceSentence(
    /** The chapter's file, as the server names it. */
    val href: String,
    /** How far into the file the sentence starts, 0 to 1. */
    val progression: Double,
    val text: String,
    /** The sentences right beside it, to tell it from another like it. */
    val before: String = "",
    val after: String = "",
    /** When it is spoken, in seconds of the audiobook. */
    val start: Double = 0.0,
    val end: Double = 0.0,
)

/** Where listening to the audiobook from the page stands. */
data class VoiceState(
    /** This book can be listened to from the page: "Listen" is shown. */
    val offered: Boolean = false,
    /** Listening was started here (or the audiobook of this book was already playing). */
    val on: Boolean = false,
    /** The page goes with the voice; false after a turn by hand, until [VoiceFollow.back]. */
    val following: Boolean = false,
    val playing: Boolean = false,
    val speed: Float = 1f,
    val speeds: List<Float> = emptyList(),
    val sentence: VoiceSentence? = null,
    /** The audiobook could not be played. */
    val failed: Boolean = false,
)

/** "Listen" in the ebook reader. The app has the audiobook's player; the reader shows the page. */
interface VoiceFollow {
    val state: StateFlow<VoiceState>

    /** The book is open: how a place of one of its files is a place in the whole book. */
    fun opened(placeOf: (href: String, progression: Double) -> BookPosition?) {}

    /** Plays from the first sentence on the page that starts at [page]. */
    fun listen(page: BookPosition?)

    /** Plays from the sentence with the selected words. */
    fun listenFrom(
        selected: String,
        before: String,
        after: String,
        at: BookPosition?,
    )

    /** Where the voice is this instant, in seconds of the audiobook. */
    fun positionNow(): Double

    /** The user turned or moved by hand. */
    fun letGo()

    /** "Back to the voice". */
    fun back()

    fun toggle()

    fun setSpeed(speed: Float)

    /** Pauses the audiobook and ends following. */
    fun stop()
}
