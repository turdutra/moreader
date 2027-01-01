package app.moreader.audio

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class PlaybackRulesTest {
    @Test fun `how far a pause goes back`() {
        val table =
            mapOf(
                0L to 0.0,
                9_999L to 0.0,
                10_000L to 3.0,
                59_999L to 3.0,
                60_000L to 10.0,
                299_999L to 10.0,
                300_000L to 20.0,
                1_799_999L to 20.0,
                1_800_000L to 30.0,
                86_400_000L to 30.0,
            )
        for ((pause, back) in table) assertEquals("$pause ms", back, Rewind.seconds(pause), 0.0)
    }

    @Test fun `never before the chapter, not from another place, and less what was taken already`() {
        assertEquals(480.0, Rewind.target(500.0, 500.0, 0.0, 600_000, 0.0)!!, 0.0)
        assertEquals(490.0, Rewind.target(500.0, 500.0, 0.0, 600_000, 490.0)!!, 0.0)
        assertNull(Rewind.target(500.0, 500.0, 0.0, 600_000, 500.0))
        assertNull(Rewind.target(560.0, 500.0, 0.0, 600_000, 0.0))
        // The sleep timer took 15 of the 30 already.
        assertEquals(485.0, Rewind.target(500.0, 500.0, 15.0, 8 * 3_600_000, 0.0)!!, 0.0)
        assertNull(Rewind.target(500.0, 500.0, 15.0, 30_000, 0.0))
    }

    @Test fun `what counts as a jump`() {
        assertFalse(Jumps.isJump(100.0, 130.0, explicit = false))
        assertTrue(Jumps.isJump(100.0, 161.0, explicit = false))
        assertTrue(Jumps.isJump(100.0, 95.0, explicit = true))
        assertFalse(Jumps.isJump(100.0, 100.4, explicit = true))
    }

    @Test fun `silences are skipped, but not at the end of a chapter the timer waits for`() {
        val chapter = SleepTimer.AtPosition(600.0)
        assertTrue(SleepRules.skipSilence(true, chapter, 500.0, 1f))
        assertFalse(SleepRules.skipSilence(true, chapter, 580.0, 1f))
        // At 2x the same seconds of listening are twice as much of the book.
        assertFalse(SleepRules.skipSilence(true, chapter, 550.0, 2f))
        assertTrue(SleepRules.skipSilence(true, SleepTimer.At(0), 599.0, 1f))
        assertFalse(SleepRules.skipSilence(false, null, 0.0, 1f))
    }

    @Test fun `the place goes back by the fade, and a restarted chapter timer waits for the next chapter`() {
        assertEquals(85.0, SleepRules.backFrom(100.0, 1f, 0.0), 0.0)
        assertEquals(70.0, SleepRules.backFrom(100.0, 2f, 0.0), 0.0)
        assertEquals(90.0, SleepRules.backFrom(100.0, 2f, 90.0), 0.0)
        val timeline = Timeline(listOf(TrackSpec(1, 900.0, "a")))
        val chapters = listOf(Chapter("One", 0.0), Chapter("Two", 300.0), Chapter("Three", 600.0))
        assertEquals(300.0, SleepRules.restartEnd(timeline, chapters, 100.0, 1f), 0.0)
        assertEquals(600.0, SleepRules.restartEnd(timeline, chapters, 284.0, 1f), 0.0)
    }

    @Test fun `a shake is two hard pushes within a second, a bump or a turn in bed is not`() {
        val detector = ShakeDetector()

        fun push(
            atMs: Long,
            g: Double = 3.0,
        ) = detector.sample((g * 9.81).toFloat(), 0f, 0f, atMs)

        assertFalse(push(0, g = 1.0))
        assertFalse(push(100))
        assertFalse("the same push, still", push(140))
        assertTrue(push(400))
        assertFalse(push(5_000))
        assertFalse("too long after", push(7_000))
    }

    @Test fun `the car's ids say which book, and which chapter`() {
        assertEquals(CarIds.Play(CarIds.Book(itemId = -4), 2), CarIds.parsePlay("play/i-4/2"))
        assertEquals(CarIds.Play(CarIds.Book(workId = 7), null), CarIds.parsePlay(CarIds.play(CarIds.Book(workId = 7))))
        for (bad in listOf("", "play", "play/x1", "play/w", "book/w1", "play/w1/x", "play/w1/2/3", "audiobook:9")) {
            assertNull(bad, CarIds.parsePlay(bad))
        }
    }

    @Test fun `the skip icons fit the seconds, or are plain`() {
        assertEquals(androidx.media3.session.CommandButton.ICON_SKIP_BACK_10, SkipIcons.back(10))
        assertEquals(androidx.media3.session.CommandButton.ICON_SKIP_FORWARD_15, SkipIcons.forward(15))
        assertEquals(androidx.media3.session.CommandButton.ICON_SKIP_FORWARD, SkipIcons.forward(45))
    }
}
