package app.moreader.feature.reader.speech

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.os.Handler
import android.os.Looper
import android.speech.tts.TextToSpeech
import android.speech.tts.UtteranceProgressListener
import androidx.core.content.ContextCompat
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
    }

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
) : Voicebox {
    private val app = context.applicationContext
    private val main = Handler(Looper.getMainLooper())
    private val audio = app.getSystemService(AudioManager::class.java)
    private val attributes =
        AudioAttributes
            .Builder()
            .setUsage(AudioAttributes.USAGE_MEDIA)
            .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH)
            .build()
    private val focus =
        AudioFocusRequest
            .Builder(AudioManager.AUDIOFOCUS_GAIN)
            .setAudioAttributes(attributes)
            .setWillPauseWhenDucked(true)
            .setOnAudioFocusChangeListener({ change -> if (change < 0) listener.onInterrupted() }, main)
            .build()
    private val noisy =
        object : BroadcastReceiver() {
            override fun onReceive(
                context: Context?,
                intent: Intent?,
            ) = listener.onInterrupted()
        }
    private var focused = false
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
        engine.setAudioAttributes(attributes)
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
        listener.onReady(voices)
    }

    override fun speak(
        utterance: String,
        text: String,
    ) {
        val engine = tts ?: return
        if (!focused) {
            if (audio.requestAudioFocus(focus) != AudioManager.AUDIOFOCUS_REQUEST_GRANTED) {
                listener.onInterrupted()
                return
            }
            focused = true
            ContextCompat.registerReceiver(
                app,
                noisy,
                IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY),
                ContextCompat.RECEIVER_NOT_EXPORTED,
            )
        }
        engine.speak(text.take(TextToSpeech.getMaxSpeechInputLength()), TextToSpeech.QUEUE_FLUSH, null, utterance)
    }

    override fun stop() {
        tts?.stop()
        if (focused) {
            focused = false
            audio.abandonAudioFocusRequest(focus)
            runCatching { app.unregisterReceiver(noisy) }
        }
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
