package app.moreader.feature.reader.speech

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import java.util.Locale

/** Plays the audio of one sentence, from memory. */
interface ClipPlayer {
    /** Starts [audio] at [speed] (the pitch stays); false when another app has the audio. */
    fun play(
        audio: ByteArray,
        speed: Float,
        onEnd: () -> Unit,
        onError: () -> Unit,
    ): Boolean

    /** Keeps the phone awake and the audio ours while the next sentence is on its way. */
    fun waiting()

    fun stop()

    fun release()
}

/**
 * A [Voicebox] with the server's voices beside the phone's. A server voice fetches its sentences ahead ([ClipQueue]);
 * when it fails (twice), the phone's voice goes on and that is said once.
 */
class ServerVoicebox(
    private val server: SpeechServer,
    private val language: String?,
    /** The voice chosen before for this language. */
    private val saved: String?,
    private val player: ClipPlayer,
    private val listener: Voicebox.Listener,
    phone: (Voicebox.Listener) -> Voicebox,
    private val scope: CoroutineScope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate),
) : Voicebox {
    private var queue = ClipQueue()
    private val audio = HashMap<String, ByteArray>()
    private val fetching = HashMap<String, Job>()

    private var offered: List<ServerVoice> = emptyList()
    private var listed = false
    private var phoneVoices: List<SpeechVoice>? = null
    private var phoneFailed = false
    private var announced = false

    /** The server voice in use; null: the phone speaks. */
    private var voice: String? = null
    private var speed = 1f
    private var upcoming: List<String> = emptyList()

    /** The utterance being spoken, its whole text, and the pieces of it still to be said. */
    private var utterance: String? = null
    private var text = ""
    private var pieces: List<String> = emptyList()

    private val phone: Voicebox =
        phone(
            object : Voicebox.Listener {
                override fun onReady(voices: List<SpeechVoice>) {
                    phoneVoices = voices
                    announce()
                }

                override fun onDone(utterance: String) {
                    if (this@ServerVoicebox.voice == null) listener.onDone(utterance)
                }

                override fun onFailed() {
                    // A phone without a voice for the language still reads with the server's.
                    phoneFailed = true
                    phoneVoices = phoneVoices.orEmpty()
                    if (announced && this@ServerVoicebox.voice == null) listener.onFailed() else announce()
                }

                override fun onInterrupted() {
                    if (this@ServerVoicebox.voice == null) listener.onInterrupted()
                }
            },
        )

    init {
        scope.launch {
            val all = withTimeoutOrNull(LIST_TIMEOUT_MS) { server.voices() }
            offered = serverVoicesFor(all.orEmpty(), language)
            listed = true
            announce()
        }
    }

    private fun announce() {
        val fromPhone = phoneVoices ?: return
        if (!listed || announced) return
        announced = true
        val wanted = serverVoiceId(saved)
        voice = offered.firstOrNull { it.id == wanted }?.id
        if (voice == null && phoneFailed) {
            listener.onFailed()
            return
        }
        if (voice == null && wanted == null) phone.setVoice(saved)
        listener.onVoice(if (voice != null) saved else saved?.takeIf { wanted == null })
        if (voice == null && wanted != null) listener.onFellBack()
        listener.onReady(
            offered.map {
                val locale = it.language.takeIf(String::isNotEmpty)?.let(Locale::forLanguageTag)
                val label = locale?.let { l -> "${it.name} · ${l.getDisplayName(Locale.getDefault())}" } ?: it.name
                SpeechVoice(serverChoice(it.id), label, needsNetwork = false, server = true)
            } + fromPhone,
        )
    }

    override fun prepare(upcoming: List<String>) {
        this.upcoming = upcoming
    }

    override fun speak(
        utterance: String,
        text: String,
    ) {
        if (voice == null) {
            phone.speak(utterance, text)
            return
        }
        this.utterance = utterance
        this.text = text
        pieces = serverPieces(text)
        sayPiece()
    }

    private fun sayPiece() {
        val piece = pieces.firstOrNull()
        if (piece == null) {
            utterance?.let(listener::onDone)
            return
        }
        val next = (pieces.drop(1) + upcoming.flatMap { serverPieces(it) }).take(AHEAD)
        player.waiting()
        run(ClipQueue.Event.Say(piece, next))
    }

    private fun run(event: ClipQueue.Event) {
        for (action in queue.dispatch(event)) {
            when (action) {
                is ClipQueue.Action.Fetch -> fetch(action.text)

                is ClipQueue.Action.Abort -> fetching.remove(action.text)?.cancel()

                is ClipQueue.Action.Drop -> audio.remove(action.text)

                is ClipQueue.Action.Play -> play(action.text)

                is ClipQueue.Action.GiveUp -> fallBack()

                // The player goes quiet in stop(), which also gives up the audio.
                ClipQueue.Action.Halt -> Unit
            }
        }
    }

    private fun fetch(piece: String) {
        val chosen = voice ?: return
        // Lazy: an answer that is there at once must find the job it belongs to.
        val job =
            scope.launch(start = CoroutineStart.LAZY) {
                val clip =
                    try {
                        server.audio(piece, chosen, language.orEmpty())
                    } catch (e: CancellationException) {
                        throw e
                    } catch (_: Exception) {
                        null
                    }
                if (fetching[piece] !== coroutineContext[Job]) return@launch
                fetching.remove(piece)
                if (clip != null) audio[piece] = clip
                run(if (clip != null) ClipQueue.Event.Ready(piece) else ClipQueue.Event.Failed(piece))
            }
        fetching[piece] = job
        job.start()
    }

    private fun play(piece: String) {
        val clip = audio[piece] ?: return
        val started =
            player.play(
                clip,
                speed,
                onEnd = {
                    run(ClipQueue.Event.Ended)
                    pieces = pieces.drop(1)
                    sayPiece()
                },
                onError = ::fallBack,
            )
        if (!started) listener.onInterrupted()
    }

    private fun fallBack() {
        val id = utterance ?: return
        closeQueue()
        voice = null
        player.stop()
        if (phoneFailed) {
            listener.onFailed()
            return
        }
        listener.onVoice(null)
        listener.onFellBack()
        phone.speak(id, text)
    }

    private fun closeQueue() {
        fetching.values.forEach { it.cancel() }
        fetching.clear()
        audio.clear()
        queue = ClipQueue()
    }

    override fun stop() {
        utterance = null
        if (voice == null) {
            phone.stop()
        } else {
            run(ClipQueue.Event.Stop)
            player.stop()
        }
    }

    override fun setSpeed(speed: Float) {
        this.speed = speed
        phone.setSpeed(speed)
    }

    override fun setVoice(id: String?) {
        val wanted = serverVoiceId(id)
        // What was fetched is in the other voice.
        if (wanted != voice) closeQueue()
        if (wanted == null) {
            if (voice != null) player.stop()
            voice = null
            phone.setVoice(id)
        } else {
            phone.stop()
            voice = wanted
        }
    }

    override fun release() {
        scope.cancel()
        closeQueue()
        player.release()
        phone.release()
    }

    private companion object {
        const val AHEAD = 2
        const val LIST_TIMEOUT_MS = 5_000L
    }
}
