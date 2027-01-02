package app.moreader.instep

import app.moreader.data.instep.VoiceClock
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.abs

class VoiceClockTest {
    private var now = 0L
    private val clock = VoiceClock { now }

    /** A player that wakes every 250 ms and says where it was then, and how far off the clock is at each look. */
    private fun errors(
        seconds: IntRange,
        speed: Float = 1f,
        truth: (Long) -> Double,
    ): List<Double> =
        (seconds.first * 1000L until seconds.last * 1000L step 230).map {
            now = it
            clock.at(truth(it / 250 * 250), true, speed) - truth(it)
        }

    private fun near(errors: List<Double>) {
        assertTrue("never ahead of the voice: ${errors.max()}", errors.all { it < 0.001 })
        // Three seconds of looks, and one has come just after the player woke.
        assertTrue("${errors.take(20)}", errors.drop(13).all { abs(it) < 0.03 })
    }

    @Test fun `the voice is known to a few hundredths though the player is a quarter of a second behind`() =
        near(errors(0..30) { 100 + it / 1000.0 })

    @Test fun `a player that counts before there is any sound is not believed`() =
        near(errors(0..30) { 100 + (it - 170).coerceAtLeast(0) / 1000.0 })

    @Test fun `at another speed too`() {
        errors(0..10) { 100 + it / 1000.0 }
        val faster = errors(10..40, 1.75f) { 110 + (it - 10_000) / 1000.0 * 1.75 }
        assertTrue("$faster", faster.drop(13).all { it > -0.05 && it < 0.001 })
    }

    @Test fun `a player whose second is a little longer or shorter than ours`() {
        for (second in listOf(0.9999, 1.0001)) {
            now = 0
            clock.at(0.0, false, 1f)
            val errors = errors(0..7200) { it / 1000.0 * second }
            assertTrue("${errors.max()}", errors.drop(13).all { abs(it) < 0.03 })
        }
    }

    @Test fun `a move by the listener is heard at once, either way, and a pause is where the player says`() {
        errors(0..10) { 100 + it / 1000.0 }
        now = 10_010
        assertEquals(500.0, clock.at(500.0, true, 1f), 0.0)
        now = 10_200
        assertEquals(500.15, clock.at(500.15, true, 1f), 0.0001)
        now = 10_300
        assertEquals(500.25, clock.at(500.15, true, 1f), 0.0001)
        now = 10_400
        assertEquals(95.0, clock.at(95.0, true, 1f), 0.0)
        assertEquals(94.9, clock.at(94.9, false, 1f), 0.0)
        now = 60_000
        assertEquals(94.9, clock.at(94.9, true, 1f), 0.0)
    }
}
