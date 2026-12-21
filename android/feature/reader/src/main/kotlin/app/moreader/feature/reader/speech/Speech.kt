package app.moreader.feature.reader.speech

import androidx.media3.common.Player
import kotlinx.coroutines.flow.StateFlow
import kotlinx.serialization.json.JsonObject

/** One of the phone's text-to-speech voices. */
data class SpeechVoice(
    val id: String,
    val label: String,
    /** The voice sends the text to a server of its maker to speak it. */
    val needsNetwork: Boolean,
)

/** What an engine is doing. */
data class SpeechState(
    /** The user wants it to speak (it may still be preparing the sentence). */
    val playing: Boolean = false,
    /** The end of the book was reached. */
    val ended: Boolean = false,
    /** The phone's speech engine cannot speak this (no voice data for the language, or it failed). */
    val failed: Boolean = false,
    /** Where the sentence being spoken is (the engine's own shape: the reader that started it draws it). */
    val sentence: JsonObject? = null,
    val speed: Float = 1f,
    /** The voices for the book's language. */
    val voices: List<SpeechVoice> = emptyList(),
    /** The chosen voice, or null for the phone's default. */
    val voiceId: String? = null,
)

/** One book being read aloud. Lives on the main thread. */
interface SpeechEngine {
    /** What the media session and its notification show and control. */
    val player: Player
    val state: StateFlow<SpeechState>

    fun play()

    fun pause()

    /** The next and previous sentence. */
    fun next()

    fun previous()

    fun setSpeed(speed: Float)

    fun setVoice(id: String?)

    /** Stops and frees the voice. */
    fun close()
}

/** What the reader's controls show. */
data class ReadAloudState(
    /** The book being read aloud ([app.moreader.feature.reader.ReaderBook.key]), or null. */
    val bookKey: String? = null,
    val starting: Boolean = false,
    /** It could not be started (no speech engine, or this book has no text to speak). */
    val unavailable: Boolean = false,
    val speech: SpeechState = SpeechState(),
)

/**
 * Reading aloud as the reader sees it. The app implements it: the engine then outlives a screen rotation, shares the
 * one media session with the audiobook player (reading aloud pauses the audiobook and the other way round) and is
 * stopped when the reader is left.
 */
interface ReadAloud {
    val state: StateFlow<ReadAloudState>

    /** Starts reading [bookKey] with the engine [create] makes (null: this book cannot be read aloud). */
    fun start(
        bookKey: String,
        create: suspend () -> SpeechEngine?,
    )

    fun toggle()

    fun next()

    fun previous()

    fun setSpeed(speed: Float)

    fun setVoice(id: String?)

    fun stop()
}

/** The speeds the reader offers. */
val SPEECH_SPEEDS = listOf(0.75f, 1f, 1.25f, 1.5f, 1.75f, 2f)
