package app.moreader.journal

import app.moreader.data.journal.BookProgress
import app.moreader.data.journal.ClippedText
import app.moreader.data.journal.DatePrecision
import app.moreader.data.journal.JournalBook
import app.moreader.data.journal.JournalFilter
import app.moreader.data.journal.JournalRead
import app.moreader.data.journal.buildJournal
import app.moreader.data.journal.filtered
import app.moreader.data.journal.finishedBooks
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
        assertTrue(dune.all { it.hasReview })
        assertEquals("the clippings sit on the newest read", listOf(2, 0), dune.map { it.clippings })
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
        assertEquals(listOf("read-10"), journal.filtered(JournalFilter(query = "mind-killer")).timeline.map { it.key })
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

    private fun clipped(
        work: Long,
        at: Long,
        quote: String? = null,
        id: String = "c$work-$at",
    ) = ClippedText(work, quote, id = id, createdAt = at)

    @Test fun `a book with only clippings has a card dated by the newest, without a status`() {
        // 2 January 2025 and 5 June 2025.
        val built = buildJournal(reads, reviews, { JournalBook(it, "B$it") }, listOf(clipped(9, 1_735_800_000), clipped(9, 1_749_100_000)))
        val card = built.timeline.single { it.workId == 9L }
        assertNull(card.read)
        assertEquals("work-9", card.key)
        assertEquals(2, card.clippings)
        assertEquals(java.time.LocalDate.of(2025, 6, 5), card.date)
        assertTrue(built.months().any { it.month == YearMonth.of(2025, 6) && card in it.entries })
        assertTrue(built.filtered(JournalFilter(status = ReadStatus.Finished)).timeline.none { it.workId == 9L })
        assertTrue(built.filtered(JournalFilter(year = 2025)).timeline.any { it.workId == 9L })
        assertTrue(!built.hasReadFor(9))
    }

    @Test fun `clippings sit on the newest read, and a review without a read joins them`() {
        val built =
            buildJournal(
                reads,
                reviews,
                { JournalBook(it, "B$it") },
                listOf(clipped(1, 100), clipped(4, 200), clipped(5, 300)),
            )
        assertEquals(listOf(1, 0), built.timeline.filter { it.workId == 1L }.map { it.clippings })
        assertEquals(1, built.readingNow.single().clippings)
        assertTrue(built.withoutRead.isEmpty())
        // Book 5 is only wanted: its review is on the clippings card.
        assertEquals(
            "Read it years ago",
            built.timeline
                .single { it.workId == 5L }
                .review
                ?.body,
        )
    }

    @Test fun `the search says which clipping matched, not when the title did`() {
        val built =
            buildJournal(
                reads,
                reviews,
                { JournalBook(it, "Book $it") },
                listOf(clipped(9, 1, "the spice must flow", "a"), clipped(9, 2, "nothing here", "b")),
            )
        assertEquals(
            "a",
            built
                .filtered(JournalFilter(query = "SPICE flow"))
                .timeline
                .single { it.workId == 9L }
                .matched,
        )
        assertNull(
            built
                .filtered(JournalFilter(query = "book 9"))
                .timeline
                .single()
                .matched,
        )
    }

    @Test fun `a goal counts each book once in the year it was finished, never an unknown date`() {
        assertEquals(1, journal.finishedBooks(2026))
        assertEquals(1, journal.finishedBooks(2024))
        val again = reads + read(16, 1, "2026-06-01")
        assertEquals(1, buildJournal(again, reviews, { JournalBook(it, "B") }).finishedBooks(2026))
        assertEquals(0, journal.finishedBooks(1970))
    }
}
