package app.moreader.data.instep

import kotlin.math.abs

/** The player's answer is never older than this while it plays: further off, the listener has moved. */
private const val OLDEST_S = 0.5

/** How long an answer counts: among those of so many milliseconds is one given just after the player woke. */
private const val COUNTS_MS = 5_000L

/**
 * Where the voice is at this moment. A player of sound alone sleeps between two fillings of its buffer, to spare the
 * battery, and says where it was when it last woke: up to a quarter of a second ago (Media3 1.11). A mark that goes by
 * that is late by as much.
 *
 * While it plays the answers are old or exact, not ahead. So of the lines through the last of them, each rising with the
 * speed of the voice, the highest is the one of the freshest answer, and the voice is on it. Only the first answer is
 * ahead: it is given before any sound has come out, and counts for nothing until there is another.
 */
class VoiceClock(
    private val nowMs: () -> Long,
) {
    private class Line(
        val readMs: Long,
        /** Where the voice would have been at the clock's zero. */
        val from: Double,
    )

    private val lines = ArrayDeque<Line>()
    private var first: Double? = null
    private var speed = 0f

    /** [said]: the seconds the player gives now. */
    fun at(
        said: Double,
        playing: Boolean,
        speed: Float,
    ): Double {
        if (!playing) return anew(null, said)
        val now = nowMs()
        val sinceZero = now / 1000.0 * speed
        while (lines.isNotEmpty() && now - lines.first().readMs > COUNTS_MS) lines.removeFirst()
        val moved = lines.isNotEmpty() && abs(lines.maxOf { it.from } + sinceZero - said) > OLDEST_S * speed
        if (moved || speed != this.speed) {
            this.speed = speed
            return anew(said, said)
        }
        if (lines.isEmpty()) {
            val waited = first ?: return anew(said, said)
            if (said == waited) return said
        }
        lines += Line(now, said - sinceZero)
        return lines.maxOf { it.from } + sinceZero
    }

    private fun anew(
        first: Double?,
        said: Double,
    ): Double {
        lines.clear()
        this.first = first
        return said
    }
}
