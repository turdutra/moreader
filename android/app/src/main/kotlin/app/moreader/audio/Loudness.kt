package app.moreader.audio

import android.media.audiofx.LoudnessEnhancer
import android.util.Log

/** "Louder": Android's [LoudnessEnhancer] on the player's audio session. Some devices refuse it. */
class Loudness {
    private var effect: LoudnessEnhancer? = null
    private var session = 0

    fun apply(
        audioSessionId: Int,
        on: Boolean,
    ) {
        if (on && effect != null && session == audioSessionId) return
        release()
        if (!on || audioSessionId <= 0) return
        try {
            effect =
                LoudnessEnhancer(audioSessionId).apply {
                    setTargetGain(GAIN_MB)
                    enabled = true
                }
            session = audioSessionId
        } catch (e: RuntimeException) {
            Log.w(TAG, "this device has no loudness enhancer", e)
            release()
        }
    }

    fun release() {
        try {
            effect?.release()
        } catch (e: RuntimeException) {
            Log.w(TAG, "could not release the loudness enhancer", e)
        }
        effect = null
    }

    private companion object {
        const val TAG = "Loudness"

        /** Millibels. */
        const val GAIN_MB = 900
    }
}
