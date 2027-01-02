package app.moreader.data.instep

/** The player's answer is never older than this while it plays: further behind, the listener has moved back. */
private const val OLDEST_S = 0.5

/** What the line gives up in a second, far more than two clocks differ: an answer that was fresh is not believed for ever. */
private const val LET_GO = 0.001

/**
 * Where the voice is at this moment. A player of sound alone sleeps between two fillings of its buffer, to spare the
 * battery, and says where it was when it last woke: up to a quarter of a second ago (Media3 1.11). A mark that goes by
 * that is late by as much.
 *
 * The answers are old or exact, never ahead. So of the lines through them, each rising with the speed of the voice, the
 * highest is the one of the freshest answer, and the voice is on it.
 */
class VoiceClock(
    private val nowMs: () -> Long,
) {
    private var line: Double? = null
    private var speed = 0f
    private var readAt = 0.0

    /** [said]: the seconds the player gives now. */
    fun at(
        said: Double,
        playing: Boolean,
        speed: Float,
    ): Double {
        if (!playing) {
            line = null
            return said
        }
        val now = nowMs() / 1000.0
        val fresh = said - now * speed
        val known = line?.takeIf { speed == this.speed }?.let { it - (now - readAt) * LET_GO }
        val best = if (known == null || fresh > known || known - fresh > OLDEST_S * speed) fresh else known
        line = best
        readAt = now
        this.speed = speed
        return best + now * speed
    }
}
