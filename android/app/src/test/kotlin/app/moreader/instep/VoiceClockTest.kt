package app.moreader.instep

import app.moreader.data.instep.VoiceClock
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.abs

class VoiceClockTest {
    private var now = 0L
    private val clock = VoiceClock { now }

    /** A player that wakes every [sleepMs] and says where it was then. */
    private fun errors(
        seconds: IntRange,
        sleepMs: Long,
        speed: Float = 1f,
        truth: (Long) -> Double,
    ): List<Double> =
        (seconds.first * 1000L until seconds.last * 1000L step 230).map {
            now = it
            clock.at(truth(it / sleepMs * sleepMs), true, speed) - truth(it)
        }

    @Test fun `the voice is known to a few hundredths though the player is a quarter of a second behind`() {
        val errors = errors(0..30, 250) { 100 + it / 1000.0 }
        assertTrue("${errors.take(13)}", errors.drop(12).all { abs(it) < 0.03 })
        assertTrue("never ahead of the voice", errors.all { it < 0.001 })
    }

    @Test fun `at another speed too`() {
        errors(0..10, 250) { 100 + it / 1000.0 }
        val faster = errors(10..40, 250, 1.75f) { 110 + (it - 10_000) / 1000.0 * 1.75 }
        assertTrue("$faster", faster.drop(12).all { it > -0.05 && it < 0.001 })
    }

    @Test fun `a player whose second is a little longer than ours is not run away from`() {
        val errors = errors(0..7200, 250) { it / 1000.0 * 0.9999 }
        assertTrue("${errors.max()}", errors.drop(12).all { abs(it) < 0.04 })
    }

    @Test fun `a move by the listener is heard at once, either way, and a pause is where the player says`() {
        errors(0..10, 250) { 100 + it / 1000.0 }
        now = 10_010
        assertEquals(500.0, clock.at(500.0, true, 1f), 0.0001)
        now = 10_030
        assertEquals(95.0, clock.at(95.0, true, 1f), 0.0001)
        assertEquals(94.9, clock.at(94.9, false, 1f), 0.0)
        now = 60_000
        assertEquals(94.9, clock.at(94.9, true, 1f), 0.0001)
    }
}
