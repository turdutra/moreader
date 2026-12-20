package app.moreader.audio

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SleepTimerTest {
    @Test fun `a minutes timer ends that many minutes from now`() {
        val timer = SleepTimer.start(SleepSpec.Minutes(30), nowMs = 1_000, sectionEndS = null)
        assertEquals(SleepTimer.At(1_000 + 30 * 60_000L), timer)
        assertEquals(30 * 60_000L, timer.remainingMs(1_000))
        assertEquals(0L, timer.remainingMs(10 * 60 * 60_000L))
    }

    @Test fun `the offered choices are 15, 30, 45 and 60 minutes`() {
        assertEquals(listOf(15, 30, 45, 60), SleepSpec.MINUTES)
    }

    @Test fun `a timer of zero minutes, or a chapter timer without a known end, does not start`() {
        assertNull(SleepTimer.start(SleepSpec.Minutes(0), 0, null))
        assertNull(SleepTimer.start(SleepSpec.EndOfChapter, 0, null))
        assertNull(SleepTimer.start(SleepSpec.EndOfChapter, 0, Double.NaN))
        assertEquals(SleepTimer.AtPosition(120.0), SleepTimer.start(SleepSpec.EndOfChapter, 0, 120.0))
    }

    @Test fun `no timer means full volume and never fires`() {
        val tick = (null as SleepTimer?).tick(nowMs = 5, positionS = 5.0)
        assertEquals(SleepTick(1f, false), tick)
    }

    @Test fun `the volume is full until the last 15 seconds, then fades to silence, then it fires`() {
        val timer = SleepTimer.At(endsAtMs = 100_000)
        assertEquals(SleepTick(1f, false), timer.tick(0, 0.0))
        assertEquals(SleepTick(1f, false), timer.tick(85_000, 0.0)) // exactly 15 s left
        val half = timer.tick(92_500, 0.0)
        assertEquals(0.5f, half.volume, 0.001f)
        assertFalse(half.fire)
        val last = timer.tick(99_850, 0.0)
        assertTrue(last.volume in 0f..0.02f)
        assertFalse(last.fire)
        val done = timer.tick(100_000, 0.0)
        assertEquals(0f, done.volume, 0f)
        assertTrue(done.fire)
    }

    @Test fun `the fade only goes down as time passes`() {
        val timer = SleepTimer.At(endsAtMs = 60_000)
        val volumes = (45_000L..60_000L step 1_000).map { timer.tick(it, 0.0).volume }
        assertEquals(volumes.sortedDescending(), volumes)
    }

    @Test fun `the end of chapter timer fades over the last 15 book seconds and fires at the end`() {
        val timer = SleepTimer.AtPosition(endS = 600.0)
        assertEquals(SleepTick(1f, false), timer.tick(0, 400.0))
        assertEquals(0.5f, timer.tick(0, 592.5).volume, 0.001f)
        assertFalse(timer.tick(0, 599.0).fire)
        // within the slack of the end counts as the end (positions arrive a few times a second)
        assertTrue(timer.tick(0, 599.7).fire)
        assertTrue(timer.tick(0, 640.0).fire)
    }

    @Test fun `at double speed the chapter fade is measured in wall clock time`() {
        val timer = SleepTimer.AtPosition(endS = 600.0)
        // The fade is the last 15 s of listening, which at 2x is 30 book seconds: it has not begun 30 out...
        assertEquals(1f, timer.tick(0, 570.0, speed = 2f).volume, 0f)
        // ...and is at half when 15 book seconds (7.5 s of listening) are left
        assertEquals(0.5f, timer.tick(0, 585.0, speed = 2f).volume, 0.001f)
    }

    @Test fun `the chapter timer has no countdown to show`() {
        assertNull(SleepTimer.AtPosition(10.0).remainingMs(0))
        assertNull((null as SleepTimer?).remainingMs(0))
    }
}
