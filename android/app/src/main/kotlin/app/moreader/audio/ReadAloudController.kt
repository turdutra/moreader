package app.moreader.audio

import app.moreader.feature.reader.speech.ReadAloud
import app.moreader.feature.reader.speech.ReadAloudState
import app.moreader.feature.reader.speech.SpeechEngine
import app.moreader.feature.reader.speech.SpeechServer
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/**
 * Reading aloud for the whole app (ADR 0020). It owns the engine, so a rotation or the app going to the background
 * does not stop it, and keeps it and the audiobook player from talking at once: starting one pauses the other, and
 * the one that talks has the media session.
 */
class ReadAloudController(
    /** Main-thread scope: the engines live there. */
    private val scope: CoroutineScope,
    /** The audiobook player, or null when none was ever made (nothing to pause). */
    private val audiobook: () -> PlaybackPort?,
    private val router: SessionRouter,
    private val savedSpeed: suspend () -> Float = { 1f },
    private val saveSpeed: suspend (Float) -> Unit = {},
    override val server: SpeechServer? = null,
    private val voiceFor: suspend (language: String?) -> String? = { null },
    private val saveVoice: suspend (language: String?, id: String?) -> Unit = { _, _ -> },
) : ReadAloud {
    private val _state = MutableStateFlow(ReadAloudState())
    override val state: StateFlow<ReadAloudState> = _state.asStateFlow()

    private var engine: SpeechEngine? = null
    private var jobs: List<Job> = emptyList()

    override fun start(
        bookKey: String,
        create: suspend () -> SpeechEngine?,
    ) {
        stop()
        _state.value = ReadAloudState(bookKey = bookKey, starting = true)
        audiobook()?.pause()
        jobs =
            listOf(
                scope.launch {
                    val speed = savedSpeed()
                    val made =
                        try {
                            create()
                        } catch (e: CancellationException) {
                            throw e
                        } catch (_: Exception) {
                            null
                        }
                    if (made == null) {
                        _state.value = ReadAloudState(bookKey = bookKey, unavailable = true)
                        return@launch
                    }
                    run(made, speed)
                },
            )
    }

    private fun run(
        made: SpeechEngine,
        speed: Float,
    ) {
        engine = made
        made.setSpeed(speed)
        router.attach(made.player)
        made.play()
        // Asked to speak already: only a later resume has to pause the audiobook again.
        var speaking = true
        var audiobookWasPlaying = audiobook()?.state?.value?.playing == true
        jobs = jobs +
            scope.launch {
                made.state.collect { speech ->
                    if (engine !== made) return@collect
                    _state.update { it.copy(starting = false, speech = speech) }
                    // Resumed (from the bar or the notification): the audiobook gives way again.
                    if (speech.playing && !speaking) {
                        audiobook()?.pause()
                        router.attach(made.player)
                    }
                    speaking = speech.playing
                    if (speech.ended) stop()
                }
            }
        audiobook()?.let { port ->
            jobs = jobs +
                scope.launch {
                    port.state.map { it.playing }.distinctUntilChanged().collect { playing ->
                        // Only a change to playing counts: the pause asked for above may not have arrived yet.
                        if (playing && !audiobookWasPlaying) {
                            made.pause()
                            router.detach(made.player)
                        }
                        audiobookWasPlaying = playing
                    }
                }
        }
    }

    override fun toggle() {
        val current = engine ?: return
        if (current.state.value.playing) current.pause() else current.play()
    }

    override fun next() {
        engine?.next()
    }

    override fun previous() {
        engine?.previous()
    }

    override fun setSpeed(speed: Float) {
        val current = engine ?: return
        current.setSpeed(speed)
        scope.launch { saveSpeed(speed) }
    }

    override fun setVoice(
        id: String?,
        language: String?,
    ) {
        val current = engine ?: return
        current.setVoice(id)
        scope.launch { saveVoice(language, id) }
    }

    override suspend fun savedVoice(language: String?): String? = voiceFor(language)

    override fun stop() {
        jobs.forEach { it.cancel() }
        jobs = emptyList()
        val current = engine
        engine = null
        _state.value = ReadAloudState()
        if (current != null) {
            router.detach(current.player)
            current.close()
        }
    }

    /** The book being read was left. */
    fun stopIf(bookKey: String) {
        if (_state.value.bookKey == bookKey) stop()
    }
}
