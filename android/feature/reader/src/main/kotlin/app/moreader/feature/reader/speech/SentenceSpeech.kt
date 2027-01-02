@file:OptIn(UnstableApi::class)

package app.moreader.feature.reader.speech

import android.os.Looper
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.Player
import androidx.media3.common.SimpleBasePlayer
import androidx.media3.common.util.UnstableApi
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.serialization.json.JsonObject

/** One sentence to speak, and the name the page knows it by. */
data class SpokenSentence(
    val id: String,
    val text: String,
    /** Where it is, for a source whose page does not mark it itself ([SpeechState.sentence]). */
    val locator: JsonObject? = null,
)

/**
 * Where [SentenceSpeech] gets its text: the foliate page, which cuts the chapter into blocks of sentences. Each ask
 * carries a request number; the answer comes to [SentenceSpeech.deliver] with the same one.
 */
interface SentenceSource {
    /** The block at the reading position. */
    fun start(request: Int)

    fun next(request: Int)

    fun previous(request: Int)

    /** Highlight the sentence being spoken. */
    fun mark(id: String)

    /** Nothing is spoken any more. */
    fun stop()
}

/**
 * Reads aloud sentence by sentence with a [Voicebox] (MOBI, AZW3 and FB2, which Readium's TTS navigator cannot open).
 * A block is spoken, then the next one is asked for; an empty block ends it.
 */
class SentenceSpeech(
    private val source: SentenceSource,
    title: String,
    speed: Float,
    voicebox: (Voicebox.Listener) -> Voicebox,
    looper: Looper = Looper.getMainLooper(),
) : SpeechEngine {
    private val _state = MutableStateFlow(SpeechState(playing = true, speed = speed))
    override val state: StateFlow<SpeechState> = _state.asStateFlow()

    private var sentences: List<SpokenSentence> = emptyList()
    private var following: List<String> = emptyList()
    private var index = 0
    private var request = 0
    private var waiting = false
    private var ready = false
    private var closed = false

    private val speaker = SpeechPlayer(looper, title)
    override val player: Player get() = speaker

    private val voice: Voicebox =
        voicebox(
            object : Voicebox.Listener {
                override fun onReady(voices: List<SpeechVoice>) {
                    if (closed) return
                    ready = true
                    voice.setSpeed(_state.value.speed)
                    update { it.copy(voices = voices) }
                    if (_state.value.playing) begin()
                }

                override fun onDone(utterance: String) {
                    if (closed || !_state.value.playing || utterance != utteranceId()) return
                    advance()
                }

                override fun onFailed() {
                    if (!closed) update { it.copy(failed = true, playing = false) }
                }

                override fun onInterrupted() = pause()

                override fun onVoice(id: String?) {
                    if (!closed) update { it.copy(voiceId = id) }
                }

                override fun onFellBack() {
                    if (!closed) update { it.copy(fellBack = true) }
                }
            },
        )

    private fun utteranceId() = "$request:$index"

    private fun update(change: (SpeechState) -> SpeechState) {
        _state.value = change(_state.value)
        speaker.refresh()
    }

    private fun begin() {
        if (sentences.isEmpty()) {
            ask(source::start)
        } else {
            speak()
        }
    }

    private fun ask(how: (Int) -> Unit) {
        waiting = true
        request++
        how(request)
    }

    private fun speak() {
        val sentence = sentences.getOrNull(index) ?: return
        source.mark(sentence.id)
        update { it.copy(sentence = sentence.locator) }
        voice.prepare((sentences.drop(index + 1).map { it.text } + following).take(2))
        voice.speak(utteranceId(), sentence.text)
    }

    private fun advance() {
        if (index + 1 < sentences.size) {
            index++
            speak()
        } else {
            ask(source::next)
        }
    }

    /** The answer to a `start`, `next` or `previous`; one of an older ask is ignored. */
    fun deliver(
        forRequest: Int,
        block: List<SpokenSentence>,
        /** The text of the sentences after this block, where the source knows it. */
        ahead: List<String> = emptyList(),
    ) {
        if (closed || !waiting || forRequest != request) return
        waiting = false
        sentences = block
        following = ahead
        index = 0
        if (block.isEmpty()) {
            update { it.copy(ended = true, playing = false) }
            voice.stop()
        } else if (_state.value.playing && ready) {
            speak()
        }
    }

    /**
     * Nothing more is read: the page is gone (the screen was recreated) or the media session asked to stop. Whoever
     * owns the engine closes it when it sees [SpeechState.ended].
     */
    fun end() {
        if (closed) return
        voice.stop()
        update { it.copy(ended = true, playing = false) }
    }

    override fun play() {
        if (closed || _state.value.playing || _state.value.failed) return
        update { it.copy(playing = true, ended = false) }
        if (ready && !waiting) begin()
    }

    override fun pause() {
        if (closed || !_state.value.playing) return
        update { it.copy(playing = false) }
        voice.stop()
    }

    override fun next() {
        if (closed || waiting) return
        voice.stop()
        if (index + 1 < sentences.size) {
            index++
            if (_state.value.playing) speak() else show()
        } else {
            ask(source::next)
        }
    }

    override fun previous() {
        if (closed || waiting) return
        voice.stop()
        if (index > 0) {
            index--
            if (_state.value.playing) speak() else show()
        } else {
            ask(source::previous)
        }
    }

    /** A jump while paused: the sentence is marked, not spoken. */
    private fun show() {
        val sentence = sentences.getOrNull(index) ?: return
        source.mark(sentence.id)
        update { it.copy(sentence = sentence.locator) }
    }

    override fun setSpeed(speed: Float) {
        if (closed) return
        voice.setSpeed(speed)
        update { it.copy(speed = speed) }
        // The new speed applies to the sentence from its start.
        if (_state.value.playing && ready && !waiting) {
            voice.stop()
            speak()
        }
    }

    override fun setVoice(id: String?) {
        if (closed) return
        voice.setVoice(id)
        update { it.copy(voiceId = id, fellBack = false) }
        if (_state.value.playing && ready && !waiting) {
            voice.stop()
            speak()
        }
    }

    override fun close() {
        if (closed) return
        closed = true
        voice.release()
        source.stop()
    }

    /** What the media session controls: play, pause, stop, previous and next sentence. */
    private inner class SpeechPlayer(
        looper: Looper,
        private val title: String,
    ) : SimpleBasePlayer(looper) {
        fun refresh() = invalidateState()

        override fun getState(): State {
            val speech = this@SentenceSpeech._state.value
            val item =
                MediaItemData
                    .Builder("read-aloud")
                    .setMediaItem(
                        MediaItem
                            .Builder()
                            .setMediaId("read-aloud")
                            .setMediaMetadata(MediaMetadata.Builder().setTitle(title).build())
                            .build(),
                    ).setDurationUs(C.TIME_UNSET)
                    .build()
            return State
                .Builder()
                .setAvailableCommands(COMMANDS)
                .setPlaylist(listOf(item))
                .setPlayWhenReady(speech.playing, Player.PLAY_WHEN_READY_CHANGE_REASON_USER_REQUEST)
                .setPlaybackState(if (speech.ended) Player.STATE_ENDED else Player.STATE_READY)
                .build()
        }

        override fun handleSetPlayWhenReady(playWhenReady: Boolean): ListenableFuture<*> {
            if (playWhenReady) this@SentenceSpeech.play() else this@SentenceSpeech.pause()
            return Futures.immediateVoidFuture()
        }

        override fun handleSeek(
            mediaItemIndex: Int,
            positionMs: Long,
            seekCommand: Int,
        ): ListenableFuture<*> {
            when (seekCommand) {
                Player.COMMAND_SEEK_TO_NEXT, Player.COMMAND_SEEK_TO_NEXT_MEDIA_ITEM -> this@SentenceSpeech.next()
                Player.COMMAND_SEEK_TO_PREVIOUS, Player.COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM -> this@SentenceSpeech.previous()
            }
            return Futures.immediateVoidFuture()
        }

        override fun handleStop(): ListenableFuture<*> {
            end()
            return Futures.immediateVoidFuture()
        }
    }

    private companion object {
        val COMMANDS: Player.Commands =
            Player.Commands
                .Builder()
                .addAll(
                    Player.COMMAND_PLAY_PAUSE,
                    Player.COMMAND_STOP,
                    Player.COMMAND_SEEK_TO_NEXT,
                    Player.COMMAND_SEEK_TO_PREVIOUS,
                    Player.COMMAND_GET_CURRENT_MEDIA_ITEM,
                    Player.COMMAND_GET_METADATA,
                    Player.COMMAND_GET_TIMELINE,
                ).build()
    }
}
