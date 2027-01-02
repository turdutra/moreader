package app.moreader.feature.reader.speech

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.media.MediaDataSource
import android.media.MediaPlayer
import android.media.PlaybackParams
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
import androidx.core.content.ContextCompat

internal fun speechAttributes(): AudioAttributes =
    AudioAttributes
        .Builder()
        .setUsage(AudioAttributes.USAGE_MEDIA)
        .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH)
        .build()

/** The audio while something is read aloud: focus, and the pause when the headphones come out. Main thread. */
internal class SpeechFocus(
    private val app: Context,
    private val onInterrupted: () -> Unit,
) {
    private val audio = app.getSystemService(AudioManager::class.java)
    private val request =
        AudioFocusRequest
            .Builder(AudioManager.AUDIOFOCUS_GAIN)
            .setAudioAttributes(speechAttributes())
            .setWillPauseWhenDucked(true)
            .setOnAudioFocusChangeListener({ change -> if (change < 0) onInterrupted() }, Handler(Looper.getMainLooper()))
            .build()
    private val noisy =
        object : BroadcastReceiver() {
            override fun onReceive(
                context: Context?,
                intent: Intent?,
            ) = onInterrupted()
        }
    private var held = false

    /** False when another app will not give the audio up. */
    fun acquire(): Boolean {
        if (held) return true
        if (audio.requestAudioFocus(request) != AudioManager.AUDIOFOCUS_REQUEST_GRANTED) return false
        held = true
        ContextCompat.registerReceiver(
            app,
            noisy,
            IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY),
            ContextCompat.RECEIVER_NOT_EXPORTED,
        )
        return true
    }

    fun release() {
        if (!held) return
        held = false
        audio.abandonAudioFocusRequest(request)
        runCatching { app.unregisterReceiver(noisy) }
    }
}

/** [ClipPlayer] over [MediaPlayer]: the MP3 stays in memory. */
class AndroidClipPlayer(
    context: Context,
    onInterrupted: () -> Unit,
) : ClipPlayer {
    private val app = context.applicationContext
    private val focus = SpeechFocus(app, onInterrupted)
    private val wake =
        app
            .getSystemService(PowerManager::class.java)
            .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "moreader:read-aloud")
            .apply { setReferenceCounted(false) }
    private var player: MediaPlayer? = null

    override fun play(
        audio: ByteArray,
        speed: Float,
        onEnd: () -> Unit,
        onError: () -> Unit,
    ): Boolean {
        if (!focus.acquire()) return false
        discard()
        val next = MediaPlayer()
        player = next
        try {
            next.setAudioAttributes(speechAttributes())
            next.setDataSource(Bytes(audio))
            next.setOnCompletionListener { if (player === it) onEnd() }
            next.setOnErrorListener { failed, _, _ ->
                if (player === failed) onError()
                true
            }
            next.setOnPreparedListener {
                if (player === it) {
                    it.playbackParams = PlaybackParams().setSpeed(speed).setPitch(1f)
                    it.start()
                }
            }
            next.prepareAsync()
        } catch (_: Exception) {
            discard()
            Handler(Looper.getMainLooper()).post(onError)
        }
        return true
    }

    override fun waiting() {
        focus.acquire()
        wake.acquire(WAKE_MS)
    }

    private fun discard() {
        player?.release()
        player = null
    }

    override fun stop() {
        discard()
        focus.release()
        if (wake.isHeld) wake.release()
    }

    override fun release() = stop()

    private class Bytes(
        private val data: ByteArray,
    ) : MediaDataSource() {
        override fun readAt(
            position: Long,
            buffer: ByteArray,
            offset: Int,
            size: Int,
        ): Int {
            if (position >= data.size) return -1
            val count = minOf(size.toLong(), data.size - position).toInt()
            data.copyInto(buffer, offset, position.toInt(), position.toInt() + count)
            return count
        }

        override fun getSize(): Long = data.size.toLong()

        override fun close() = Unit
    }

    private companion object {
        /** Longer than any sentence and its wait. */
        const val WAKE_MS = 3 * 60 * 1000L
    }
}

/** The server's voices beside the phone's, as the Android app uses them. */
internal fun serverVoicebox(
    context: Context,
    server: SpeechServer,
    language: String?,
    saved: String?,
    listener: Voicebox.Listener,
): Voicebox =
    ServerVoicebox(
        server = server,
        language = language,
        saved = saved,
        player = AndroidClipPlayer(context, listener::onInterrupted),
        listener = listener,
        phone = { AndroidVoicebox(context, language, it, saved.takeIf { id -> serverVoiceId(id) == null }) },
    )
