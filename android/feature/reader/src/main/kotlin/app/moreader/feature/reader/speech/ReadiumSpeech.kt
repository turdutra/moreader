@file:OptIn(ExperimentalReadiumApi::class)

package app.moreader.feature.reader.speech

import android.app.Application
import android.content.Context
import androidx.media3.common.Player
import app.moreader.feature.reader.BookFormat
import app.moreader.feature.reader.locator.BookPosition
import app.moreader.feature.reader.readium.ReadiumBook
import app.moreader.feature.reader.readium.toReadiumLocator
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.launchIn
import kotlinx.coroutines.flow.onEach
import kotlinx.coroutines.flow.update
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import org.readium.navigator.media.common.DefaultMediaMetadataProvider
import org.readium.navigator.media.common.MediaNavigator
import org.readium.navigator.media.tts.TtsNavigator
import org.readium.navigator.media.tts.TtsNavigatorFactory
import org.readium.navigator.media.tts.android.AndroidTtsEngine
import org.readium.navigator.media.tts.android.AndroidTtsPreferences
import org.readium.navigator.media.tts.android.AndroidTtsSettings
import org.readium.r2.shared.ExperimentalReadiumApi
import org.readium.r2.shared.util.Try
import java.io.File
import java.util.Locale

private typealias Navigator =
    TtsNavigator<AndroidTtsSettings, AndroidTtsPreferences, AndroidTtsEngine.Error, AndroidTtsEngine.Voice>

/**
 * Reads an EPUB aloud with Readium's TTS navigator and the Android voices. It opens the book again for itself, so
 * it goes on when the reading screen is recreated or the app is in the background.
 */
class ReadiumSpeech private constructor(
    private val book: ReadiumBook,
    private val navigator: Navigator,
) : SpeechEngine {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private val _state = MutableStateFlow(SpeechState())
    override val state: StateFlow<SpeechState> = _state.asStateFlow()
    override val player: Player = navigator.asMedia3Player()
    private var speed = 1f
    private var voiceId: String? = null

    init {
        combine(navigator.playback, navigator.location, navigator.settings) { playback, location, settings ->
            val language = settings.language.locale.language
            _state.update {
                SpeechState(
                    playing = playback.playWhenReady && playback.state !is MediaNavigator.State.Ended,
                    ended = playback.state is MediaNavigator.State.Ended,
                    failed = playback.state is MediaNavigator.State.Failure,
                    sentence = Json.parseToJsonElement(location.utteranceLocator.toJSON().toString()) as JsonObject,
                    speed = settings.speed.toFloat(),
                    voices = voicesFor(language),
                    voiceId = voiceId,
                )
            }
        }.launchIn(scope)
    }

    private fun voicesFor(language: String): List<SpeechVoice> =
        navigator.voices
            .filter { it.language.locale.language == language }
            .map { voice ->
                val locale = voice.language.locale
                SpeechVoice(voice.id.value, "${locale.getDisplayName(Locale.getDefault())} · ${voice.id.value}", voice.requiresNetwork)
            }.sortedWith(compareBy<SpeechVoice> { it.needsNetwork }.thenBy { it.label })

    override fun play() = navigator.play()

    override fun pause() = navigator.pause()

    override fun next() = navigator.skipToNextUtterance()

    override fun previous() = navigator.skipToPreviousUtterance()

    override fun setSpeed(speed: Float) {
        this.speed = speed
        submit()
    }

    override fun setVoice(id: String?) {
        voiceId = id
        submit()
        _state.update { it.copy(voiceId = id) }
    }

    private fun submit() {
        val language = navigator.settings.value.language
        val chosen = voiceId?.let { mapOf(language to AndroidTtsEngine.Voice.Id(it)) }.orEmpty()
        navigator.submitPreferences(AndroidTtsPreferences(speed = speed.toDouble(), voices = chosen))
    }

    override fun close() {
        scope.cancel()
        navigator.close()
        book.close()
    }

    companion object {
        /**
         * Opens [file] for reading aloud from [start] (null: the beginning). Null when the book has no text to speak or
         * the phone has no speech engine. [onStopRequested] is the media session asking to stop.
         */
        suspend fun create(
            context: Context,
            file: File,
            start: BookPosition?,
            title: String,
            speed: Float,
            onStopRequested: () -> Unit,
        ): ReadiumSpeech? {
            val application = context.applicationContext as Application
            val book =
                when (val opened = ReadiumBook.open(context, file, BookFormat.Epub)) {
                    is Try.Success -> opened.value
                    is Try.Failure -> return null
                }
            var done = false
            try {
                val author = book.publication.metadata.authors
                    .joinToString { it.name }
                    .ifEmpty { null }
                val factory =
                    TtsNavigatorFactory(
                        application,
                        book.publication,
                        metadataProvider = DefaultMediaMetadataProvider(title, author),
                    ) ?: return null
                val listener =
                    object : TtsNavigator.Listener {
                        override fun onStopRequested() = onStopRequested()
                    }
                val locator = start?.toReadiumLocator(book.publication, BookFormat.Epub)
                val navigator =
                    when (val made = factory.createNavigator(listener, locator, AndroidTtsPreferences(speed = speed.toDouble()))) {
                        is Try.Success -> made.value
                        is Try.Failure -> return null
                    }
                done = true
                return ReadiumSpeech(book, navigator)
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                return null
            } finally {
                if (!done) book.close()
            }
        }
    }
}
