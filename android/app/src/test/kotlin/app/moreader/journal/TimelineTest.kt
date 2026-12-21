package app.moreader.journal

import app.moreader.data.journal.BookProgress
import app.moreader.data.journal.ClippedText
import app.moreader.data.journal.DatePrecision
import app.moreader.data.journal.JournalBook
import app.moreader.data.journal.JournalFilter
import app.moreader.data.journal.JournalRead
import app.moreader.data.journal.buildJournal
import app.moreader.data.journal.filtered
import app.moreader.data.journal.hasReadFor
import app.moreader.data.journal.months
import app.moreader.data.journal.target
import app.moreader.data.model.ReadStatus
import app.moreader.data.sync.MyReview
import app.moreader.ui.journal.JournalRow
import app.moreader.ui.journal.journalRows
import app.moreader.ui.journal.rowIndexOf
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.time.YearMonth

/** The timeline built from what Room holds, and where a link into it scrolls (ADR 0023). */
class TimelineTest {
    private val titles = mapOf(1L to "Dune", 2L to "Émma", 3L to "Ulysses", 4L to "Solaris", 5L to "Persuasion")

    private fun read(
        id: Long,
        work: Long,
        finished: String? = null,
        status: ReadStatus = ReadStatus.Finished,
        precision: DatePrecision = DatePrecision.Day,
        started: String? = null,
    ) = JournalRead(id, work, status, started, finished, precision, createdAt = 0)

    private val reads =
        listOf(
            read(10, 1, "2026-03-05"),
            read(11, 1, "2024-07-01", precision = DatePrecision.Month),
            read(12, 2, "2026-03-20", status = ReadStatus.Abandoned),
            read(13, 3, precision = DatePrecision.Unknown),
            read(14, 4, status = ReadStatus.Reading, started = "2026-04-01"),
            read(15, 5, status = ReadStatus.Want),
        )

    private val reviews =
        mapOf(
            1L to MyReview(9, "Spice and sand"),
            2L to MyReview(null, ""),
            // Rated without any read.
            5L to MyReview(8, "Read it years ago"),
        )

    private val journal =
        buildJournal(
            reads,
            reviews,
            books = { JournalBook(it, titles.getValue(it), authors = if (it == 1L) "Frank Herbert" else "") },
            clippings = listOf(ClippedText(1, "Fear is the mind-killer"), ClippedText(1, note = "again")),
            progress = mapOf(4L to BookProgress(40, 33.0, 500)),
        )

    @Test fun `entries are grouped by month, newest first, with the unknown dates under Earlier`() {
        val months = journal.months()
        assertEquals(listOf(YearMonth.of(2026, 3), YearMonth.of(2024, 7), null), months.map { it.month })
        assertEquals(listOf("read-12", "read-10"), months[0].entries.map { it.key })
        assertEquals(listOf("read-11"), months[1].entries.map { it.key })
        // The read of unknown date, then the review that has no read at all.
        assertEquals(listOf("read-13", "work-5"), months[2].entries.map { it.key })
        assertEquals(listOf(2026, 2024), journal.years)
    }

    @Test fun `a book read twice appears twice and its one review sits on the newest read`() {
        val dune = journal.timeline.filter { it.workId == 1L }
        assertEquals(listOf(10L, 11L), dune.map { it.read!!.id })
        assertEquals("Spice and sand", dune[0].review!!.body)
        assertNull(dune[1].review)
        assertTrue(dune.all { it.hasReview && it.clippings == 2 })
        assertEquals(
            33.0,
            journal.readingNow
                .single()
                .progress!!
                .percent,
            0.0,
        )
        assertTrue(journal.hasReadFor(4))
        // "Want to read" is not a read of the journal.
        assertTrue(!journal.hasReadFor(5))
    }

    @Test fun `filters narrow the timeline and leave Reading now alone`() {
        assertEquals(listOf("read-12", "read-10"), journal.filtered(JournalFilter(year = 2026)).timeline.map { it.key })
        assertEquals(listOf("read-12"), journal.filtered(JournalFilter(status = ReadStatus.Abandoned)).timeline.map { it.key })
        assertEquals(listOf("read-10"), journal.filtered(JournalFilter(withReview = true)).timeline.map { it.key })
        // A year or a status leaves the reviews without a read out; a search looks into them too.
        assertTrue(journal.filtered(JournalFilter(year = 2026)).withoutRead.isEmpty())
        assertEquals(listOf("work-5"), journal.filtered(JournalFilter(query = "years ago")).withoutRead.map { it.key })
        // Title and author ignore case and accents; clipped words count too.
        assertEquals(listOf("read-12"), journal.filtered(JournalFilter(query = "emma")).timeline.map { it.key })
        assertEquals(listOf("read-10", "read-11"), journal.filtered(JournalFilter(query = "mind-killer")).timeline.map { it.key })
        assertEquals(listOf("read-10", "read-11"), journal.filtered(JournalFilter(query = "HERBERT")).timeline.map { it.key })
        assertEquals(1, journal.filtered(JournalFilter(year = 1999)).readingNow.size)
    }

    @Test fun `a link lands on the read it names, else on the entry that carries the review`() {
        assertEquals("read-11", journal.target(11, null)!!.key)
        assertEquals("read-10", journal.target(null, 1)!!.key)
        assertEquals("read-10", journal.target(999, 1)!!.key)
        assertEquals("read-14", journal.target(null, 4)!!.key)
        assertEquals("work-5", journal.target(null, 5)!!.key)
        assertNull(journal.target(null, 77))
    }

    @Test fun `the scroll target is the row of the entry, below the strip, reading now and the month headers`() {
        val rows = journalRows(journal)
        assertEquals(JournalRow.Stats, rows[0])
        assertEquals(JournalRow.ReadingNowHeader, rows[1])
        assertEquals(2, rowIndexOf(rows, "read-14"))
        assertEquals(JournalRow.MonthHeader(YearMonth.of(2026, 3)), rows[3])
        assertEquals(5, rowIndexOf(rows, "read-10"))
        assertEquals(rows.size - 1, rowIndexOf(rows, "work-5"))
        assertEquals(-1, rowIndexOf(rows, "read-999"))
    }

    @Test fun `an empty journal says so`() {
        val empty = buildJournal(emptyList(), emptyMap(), books = { JournalBook(it, "") })
        assertEquals(listOf(JournalRow.Stats, JournalRow.Nothing), journalRows(empty))
    }
}
