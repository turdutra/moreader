package app.moreader.audio

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Test

class TimelineTest {
    // Three files of 100 s, 200 s and 50 s: the book is 350 s long.
    private val book = Timeline(listOf(TrackSpec(1, 100.0, "One"), TrackSpec(2, 200.0, "Two"), TrackSpec(3, 50.0, "Three")))

    @Test fun `the total is the sum of the tracks and each track starts where the previous ended`() {
        assertEquals(350.0, book.totalS, 0.0)
        assertEquals(listOf(0.0, 100.0, 300.0), book.offsets)
    }

    @Test fun `a position is found in the right track with the offset inside it`() {
        assertEquals(TrackPosition(0, 40.0), book.locate(40.0))
        assertEquals(TrackPosition(1, 0.0), book.locate(100.0)) // the boundary belongs to the next track
        assertEquals(TrackPosition(1, 199.5), book.locate(299.5))
        assertEquals(TrackPosition(2, 25.0), book.locate(325.0))
    }

    @Test fun `past the end is the end of the last track, before the start is the start`() {
        assertEquals(TrackPosition(2, 50.0), book.locate(9999.0))
        assertEquals(TrackPosition(0, 0.0), book.locate(-5.0))
        assertEquals(TrackPosition(0, 0.0), book.locate(Double.NaN))
    }

    @Test fun `track and offset convert back to the same position`() {
        for (p in listOf(0.0, 99.0, 100.0, 250.0, 300.0, 349.0)) {
            val at = book.locate(p)
            assertEquals(p, book.toPosition(at.index, at.offsetS), 1e-9)
        }
        // An offset past the track's end stays inside that track.
        assertEquals(100.0, book.toPosition(0, 500.0), 0.0)
    }

    @Test fun `skipping stays inside the book`() {
        assertEquals(30.0, book.skip(45.0, -15.0), 0.0)
        assertEquals(0.0, book.skip(10.0, -15.0), 0.0)
        assertEquals(350.0, book.skip(340.0, 30.0), 0.0)
        assertEquals(130.0, book.skip(100.0, 30.0), 0.0) // across a file boundary
    }

    @Test fun `a track of unknown length is skipped when locating`() {
        val t = Timeline(listOf(TrackSpec(1, 100.0, "a"), TrackSpec(2, 0.0, "b"), TrackSpec(3, 50.0, "c")))
        assertEquals(150.0, t.totalS, 0.0)
        assertEquals(TrackPosition(2, 0.0), t.locate(100.0))
    }

    @Test fun `learning the real length of a track moves the later ones`() {
        val t = book.withDuration(0, 110.0)
        assertEquals(360.0, t.totalS, 0.0)
        assertEquals(TrackPosition(1, 0.0), t.locate(110.0))
        assertSame(book, book.withDuration(0, 100.0)) // unchanged length: same timeline
    }

    @Test fun `resume goes to the saved position, but not for a finished book or a nonsense position`() {
        assertEquals(120.0, book.resumePosition(SavedPosition(120.0, 34.0)), 0.0)
        assertEquals(0.0, book.resumePosition(SavedPosition(120.0, 99.5)), 0.0)
        assertEquals(0.0, book.resumePosition(SavedPosition(349.5, 80.0)), 0.0) // within a second of the end
        assertEquals(345.0, book.resumePosition(SavedPosition(345.0, 90.0)), 0.0)
        assertEquals(0.0, book.resumePosition(SavedPosition(null, 10.0)), 0.0)
        assertEquals(0.0, book.resumePosition(null), 0.0)
    }

    @Test fun `chapters from the server are sorted and cut to the book`() {
        val rows = listOf("Two" to 200.0, "One" to 0.0, "Gone" to 900.0, "No time" to null)
        val chapters = Chapters.fromRows(rows, 350.0)
        assertEquals(listOf("One", "Two"), chapters.map { it.title })
    }

    @Test fun `a book without chapters uses one chapter per file`() {
        val chapters = Chapters.fromTracks(book)
        assertEquals(listOf("One" to 0.0, "Two" to 100.0, "Three" to 300.0), chapters.map { it.title to it.startS })
    }

    @Test fun `the chapter at a position, its end, and previous and next`() {
        val chapters = listOf(Chapter("A", 0.0), Chapter("B", 100.0), Chapter("C", 300.0))
        assertEquals(1, Chapters.indexAt(chapters, 150.0))
        assertEquals(1, Chapters.indexAt(chapters, 100.0))
        assertEquals(-1, Chapters.indexAt(emptyList(), 10.0))
        assertEquals(300.0, Chapters.endOf(chapters, 1, 350.0), 0.0)
        assertEquals(350.0, Chapters.endOf(chapters, 2, 350.0), 0.0)
        // "previous" restarts the chapter unless it only just began
        assertEquals(100.0, Chapters.previousStart(chapters, 150.0), 0.0)
        assertEquals(0.0, Chapters.previousStart(chapters, 101.0), 0.0)
        assertEquals(0.0, Chapters.previousStart(chapters, 2.0), 0.0)
        assertEquals(300.0, Chapters.nextStart(chapters, 150.0)!!, 0.0)
        assertNull(Chapters.nextStart(chapters, 320.0))
    }

    @Test fun `the end of the section is the chapter end, or the file end without chapters`() {
        val chapters = listOf(Chapter("A", 0.0), Chapter("B", 120.0))
        assertEquals(120.0, Chapters.currentSectionEnd(book, chapters, 50.0), 0.0)
        assertEquals(350.0, Chapters.currentSectionEnd(book, chapters, 200.0), 0.0)
        assertEquals(100.0, Chapters.currentSectionEnd(book, emptyList(), 50.0), 0.0)
        assertEquals(300.0, Chapters.currentSectionEnd(book, emptyList(), 250.0), 0.0)
    }
}
