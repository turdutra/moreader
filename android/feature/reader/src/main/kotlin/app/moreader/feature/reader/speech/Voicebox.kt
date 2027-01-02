package app.moreader.feature.reader.speech

import android.content.Context
import android.os.Handler
import android.os.Looper
import android.speech.tts.TextToSpeech
import android.speech.tts.UtteranceProgressListener
import java.util.Locale

/** The phone's speech engine as [SentenceSpeech] needs it. Callbacks arrive on the main thread. */
interface Voicebox {
    interface Listener {
        /** The engine is usable; [voices] are those of the book's language (empty: none installed). */
        fun onReady(voices: List<SpeechVoice>)

        fun onDone(utterance: String)

        /** It cannot speak (no engine, no voice data for the language, or an utterance failed). */
        fun onFailed()

        /** Another app took the audio, or the headphones came out: stop talking. */
        fun onInterrupted()

        /** The voice in use, when the voicebox chose it (the one chosen before, or after a failure). */
        fun onVoice(id: String?) = Unit

        /** The server's voice is not there: the phone's goes on. */
        fun onFellBack() = Unit
    }

    /** What will be said after the next [speak], for a voice that gets its sentences ready ahead. */
    fun prepare(upcoming: List<String>) = Unit

    fun speak(
        utterance: String,
        text: String,
    )

    fun stop()

    fun setSpeed(speed: Float)

    fun setVoice(id: String?)

    fun release()
}

/** [Voicebox] over [TextToSpeech], with audio focus and the unplugged-headphones pause. */
class AndroidVoicebox(
    context: Context,
    private val language: String?,
    private val listener: Voicebox.Listener,
    /** The voice chosen before for this language. */
    private val saved: String? = null,
) : Voicebox {
    private val app = context.applicationContext
    private val main = Handler(Looper.getMainLooper())
    private val focus = SpeechFocus(app, listener::onInterrupted)
    private var released = false
    private var tts: TextToSpeech? = null

    init {
        tts =
            TextToSpeech(app) { status ->
                main.post { if (!released) started(status) }
            }
    }

    private fun started(status: Int) {
        val engine = tts
        if (engine == null || status != TextToSpeech.SUCCESS) {
            listener.onFailed()
            return
        }
        engine.setAudioAttributes(speechAttributes())
        val locale = language?.let(Locale::forLanguageTag) ?: Locale.getDefault()
        if (engine.setLanguage(locale) < TextToSpeech.LANG_AVAILABLE) {
            listener.onFailed()
            return
        }
        engine.setOnUtteranceProgressListener(
            object : UtteranceProgressListener() {
                override fun onStart(utteranceId: String?) = Unit

                override fun onDone(utteranceId: String?) {
                    main.post { if (!released) listener.onDone(utteranceId.orEmpty()) }
                }

                @Deprecated("Deprecated in Java")
                override fun onError(utteranceId: String?) {
                    main.post { if (!released) listener.onFailed() }
                }
            },
        )
        val voices =
            runCatching { engine.voices.orEmpty() }
                .getOrDefault(emptySet())
                .filter { it.locale.language == locale.language }
                .map {
                    SpeechVoice(
                        it.name,
                        "${it.locale.getDisplayName(Locale.getDefault())} · ${it.name}",
                        it.isNetworkConnectionRequired,
                    )
                }.sortedWith(compareBy<SpeechVoice> { it.needsNetwork }.thenBy { it.label })
        if (saved != null && voices.any { it.id == saved }) {
            setVoice(saved)
            listener.onVoice(saved)
        }
        listener.onReady(voices)
    }

    override fun speak(
        utterance: String,
        text: String,
    ) {
        val engine = tts ?: return
        if (!focus.acquire()) {
            listener.onInterrupted()
            return
        }
        engine.speak(text.take(TextToSpeech.getMaxSpeechInputLength()), TextToSpeech.QUEUE_FLUSH, null, utterance)
    }

    override fun stop() {
        tts?.stop()
        focus.release()
    }

    override fun setSpeed(speed: Float) {
        tts?.setSpeechRate(speed)
    }

    override fun setVoice(id: String?) {
        val engine = tts ?: return
        val voice = if (id == null) engine.defaultVoice else engine.voices.orEmpty().firstOrNull { it.name == id }
        voice?.let { engine.voice = it }
    }

    override fun release() {
        stop()
        released = true
        tts?.shutdown()
        tts = null
    }
}
