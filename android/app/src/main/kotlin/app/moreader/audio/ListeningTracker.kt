package app.moreader.audio

import java.util.UUID

/** A piece of listening time on its way to `POST /items/{id}/listening`. */
data class ListeningChunk(
    val seconds: Int,
    /** Unix seconds. */
    val startedAt: Long,
    /** Chosen once per chunk: a retry of the same chunk is not counted twice by the server. */
    val clientId: String,
)

/**
 * Counts listening time and cuts it into chunks (same rules as web/src/lib/player/listening.ts).
 * Time is wall-clock time while the audio plays, so an hour at 2x speed is half an hour listened.
 * Call [tick] on every position update while playing and [flush] when playback stops.
 */
class ListeningTracker(
    private val chunkSeconds: Int = 60,
    /** The most one tick may add: a suspended phone must not count as listening. */
    private val maxTickSeconds: Double = 5.0,
    private val newClientId: () -> String = { UUID.randomUUID().toString() },
) {
    private var counted = 0.0
    private var startedAtMs = 0L
    private var lastMs: Long? = null

    /** Playback is running at [nowMs]. Returns the chunk that became full, if any. */
    fun tick(nowMs: Long): ListeningChunk? {
        val last = lastMs
        if (last != null) {
            val delta = (nowMs - last) / 1000.0
            if (delta > 0) {
                if (counted == 0.0) startedAtMs = last
                counted += minOf(delta, maxTickSeconds)
            }
        }
        lastMs = nowMs
        return if (counted >= chunkSeconds) cut(chunkSeconds.toDouble()) else null
    }

    /** Playback stopped (paused, ended, closed). Closes the running stretch and returns what is owed. */
    fun flush(nowMs: Long): ListeningChunk? {
        tick(nowMs)
        lastMs = null
        return if (counted >= 1) cut(counted) else null
    }

    /** Forget the running stretch without counting it (a seek or a new book resets the clock). */
    fun reset() {
        lastMs = null
    }

    private fun cut(seconds: Double): ListeningChunk {
        val whole = seconds.toInt().coerceIn(1, 3600)
        val chunk = ListeningChunk(whole, startedAtMs / 1000, newClientId())
        counted = (counted - whole).coerceAtLeast(0.0)
        startedAtMs = lastMs ?: startedAtMs
        return chunk
    }
}
