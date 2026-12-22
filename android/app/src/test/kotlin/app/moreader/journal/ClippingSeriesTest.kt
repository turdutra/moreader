package app.moreader.journal

import app.moreader.data.journal.Clipping
import app.moreader.data.journal.ClippingRow
import app.moreader.data.journal.JournalBook
import app.moreader.data.journal.JournalData
import app.moreader.data.journal.JournalFilter
import app.moreader.data.journal.JournalRead
import app.moreader.data.journal.buildJournal
import app.moreader.data.journal.clippedVolumes
import app.moreader.data.journal.clippingRows
import app.moreader.data.journal.excerpt
import app.moreader.data.journal.filtered
import app.moreader.data.journal.isComic
import app.moreader.data.model.ClippingKind
import app.moreader.data.model.ReadStatus
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The clippings of a series, and what the search finds in them (ADR 0023). */
class ClippingSeriesTest {
    private fun clip(
        id: String,
        work: Long,
        note: String? = null,
        page: Int = 0,
        quote: String? = null,
        kind: ClippingKind = ClippingKind.Page,
    ) = Clipping(id, work, work * 10, null, kind, quote, note, null, page, null, null, null, page.toLong())

    private val books =
        mapOf(
            1L to JournalBook(1, "Vol B", seriesId = 9, seriesIndex = 2.0, comic = true),
            2L to JournalBook(2, "Vol A", seriesId = 9, seriesIndex = 1.0),
            3L to JournalBook(3, "Special", seriesId = 9),
            4L to JournalBook(4, "Elsewhere"),
            5L to JournalBook(5, "Vol C, nothing kept", seriesId = 9, seriesIndex = 3.0),
        )

    private fun data(
        clippings: List<Clipping>,
        reads: List<JournalRead> = emptyList(),
    ) = JournalData(buildJournal(reads, emptyMap(), { books.getValue(it) }, clippings.map { it.text() }), clippings, books)

    private fun Clipping.text() = app.moreader.data.journal
        .ClippedText(workId, quote, note, id, createdAt)

    private val clips =
        listOf(clip("b2", 1, page = 7), clip("b1", 1, page = 2), clip("a", 2, "Ünder the sea"), clip("s", 3), clip("x", 4))

    @Test fun `volumes with clippings go by index, then title, and in the server's order when known`() {
        assertEquals(listOf(2L, 1L, 3L), data(clips).clippedVolumes(1))
        assertEquals(listOf(3L, 1L, 2L), data(clips).clippedVolumes(1, listOf(3, 1, 2)))
        assertEquals(listOf(4L), data(clips).clippedVolumes(4))
        assertTrue(data(clips).isComic(1))
        assertEquals(false, data(clips).isComic(4))
    }

    @Test fun `the whole series has a heading per volume, each in book order, narrowed by search and kind`() {
        val d = data(clips)
        val rows = d.clippingRows(d.clippedVolumes(1), headings = true)
        assertEquals(
            listOf("volume-2", "a", "volume-1", "b1", "b2", "volume-3", "s"),
            rows.map { it.key },
        )
        assertEquals("Vol A", (rows.first() as ClippingRow.Volume).title)
        assertEquals(listOf("volume-2", "a"), d.clippingRows(d.clippedVolumes(1), headings = true, query = "under").map { it.key })
    }

    @Test fun `a book being read says which clipping matched`() {
        val d = data(listOf(clip("n", 1, "a lighthouse")), listOf(JournalRead(1, 1, ReadStatus.Reading)))
        assertNull(
            d.journal.readingNow
                .single()
                .matched,
        )
        assertEquals(
            "n",
            d.journal
                .filtered(JournalFilter(query = "lighthouse"))
                .readingNow
                .single()
                .matched,
        )
        assertNull(
            d.journal
                .filtered(JournalFilter(query = "absent"))
                .readingNow
                .single()
                .matched,
        )
    }

    @Test fun `an excerpt is cut around what was found`() {
        val text = "word ".repeat(100) + "Lighthouse at the end"
        assertTrue(excerpt(text, listOf("lighthouse")).startsWith("…"))
        assertTrue("Lighthouse" in excerpt(text, listOf("lighthouse")))
        assertEquals("short note", excerpt("short note", listOf("note")))
    }

    @Test fun `an excerpt finds its place where folding changes the length`() {
        // Decomposed accents: folding drops one character for each.
        val text = "e\u0301".repeat(200) + " the lighthouse stands"
        assertTrue("lighthouse" in excerpt(text, listOf("lighthouse"), before = 10))
        assertTrue(excerpt(text, listOf("lighthouse"), before = 10).length < 40)
    }
}
