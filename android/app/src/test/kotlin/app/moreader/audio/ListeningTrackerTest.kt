package app.moreader.audio

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

class ListeningTrackerTest {
    private var ids = 0
    private val tracker = ListeningTracker(newClientId = { "chunk-${++ids}" })

    @Test fun `a minute of playing becomes one chunk with its own client id`() {
        var chunk: ListeningChunk? = null
        var now = 1_000_000L
        tracker.tick(now)
        repeat(61) {
            now += 1_000
            chunk = tracker.tick(now) ?: chunk
        }
        val c = chunk!!
        assertEquals(60, c.seconds)
        assertEquals("chunk-1", c.clientId)
        assertEquals(1_000L, c.startedAt)
    }

    @Test fun `stopping hands out what was counted so far, and a second flush has nothing`() {
        tracker.tick(0)
        tracker.tick(4_000)
        val chunk = tracker.flush(4_800)!!
        assertEquals(4, chunk.seconds)
        assertNull(tracker.flush(5_000))
    }

    @Test fun `less than a second is not worth a chunk`() {
        tracker.tick(0)
        assertNull(tracker.flush(600))
    }

    @Test fun `a long gap between ticks counts as at most a few seconds (the phone slept)`() {
        tracker.tick(0)
        tracker.tick(3_600_000)
        val chunk = tracker.flush(3_600_000)!!
        assertEquals(5, chunk.seconds)
    }

    @Test fun `a seek resets the clock without counting the jump`() {
        tracker.tick(0)
        tracker.tick(2_000)
        tracker.reset()
        tracker.tick(100_000) // first tick after the reset only starts the clock
        tracker.tick(101_000)
        assertEquals(3, tracker.flush(101_000)!!.seconds)
    }

    @Test fun `every chunk gets a new client id`() {
        tracker.tick(0)
        tracker.tick(3_000)
        val a = tracker.flush(3_000)!!
        tracker.tick(10_000)
        tracker.tick(12_000)
        val b = tracker.flush(12_000)!!
        assertNotNull(a.clientId)
        assertNotEquals(a.clientId, b.clientId)
    }

    @Test fun `the default client id is a uuid`() {
        val t = ListeningTracker()
        t.tick(0)
        t.tick(2_000)
        val id = t.flush(2_000)!!.clientId
        assertEquals(36, id.length)
        assertEquals(5, id.split('-').size)
    }
}
