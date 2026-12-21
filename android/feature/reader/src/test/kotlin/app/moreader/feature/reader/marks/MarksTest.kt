package app.moreader.feature.reader.marks

import app.moreader.feature.reader.locator.BookPosition
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class MarksTest {
    private fun mark(
        id: String,
        href: String,
        progression: Double,
        total: Double,
        highlight: Boolean = false,
    ) = ReaderMark(
        id,
        highlight,
        Json.parseToJsonElement(
            """{"href":"$href","locations":{"progression":$progression,"totalProgression":$total}}""",
        ) as JsonObject,
        HighlightColor.Yellow,
        null,
    )

    @Test fun `the bookmark of a page is the one at the same place of the same chapter`() {
        val marks = listOf(mark("h", "c1.xhtml", 0.5, 0.1, highlight = true), mark("b", "c1.xhtml", 0.5, 0.1))
        val here = BookPosition("c1.xhtml", progression = 0.5, totalProgression = 0.1)
        assertEquals("b", marks.bookmarkAt(here)?.id)
        assertEquals("b", marks.bookmarkAt(here.copy(href = "/c1.xhtml"))?.id)
        assertNull(marks.bookmarkAt(here.copy(progression = 0.53)))
        assertNull(marks.bookmarkAt(here.copy(href = "c2.xhtml")))
        assertNull(marks.bookmarkAt(null))
    }

    @Test fun `a pdf bookmark is its page`() {
        val marks =
            listOf(
                ReaderMark("p", false, BookPosition.pdf(3, 10).toJson(), HighlightColor.Yellow, null),
            )
        assertEquals("p", marks.bookmarkAt(BookPosition.pdf(3, 10))?.id)
        assertNull(marks.bookmarkAt(BookPosition.pdf(4, 10)))
    }

    @Test fun `marks are listed in reading order`() {
        val marks = listOf(mark("late", "c3", 0.1, 0.9), mark("early", "c1", 0.1, 0.1), mark("middle", "c2", 0.1, 0.5))
        assertEquals(listOf("early", "middle", "late"), marks.inReadingOrder().map { it.id })
    }

    @Test fun `an unknown colour is drawn yellow`() {
        assertEquals(HighlightColor.Purple, HighlightColor.of("purple"))
        assertEquals(HighlightColor.Yellow, HighlightColor.of("turquoise"))
        assertEquals(HighlightColor.Yellow, HighlightColor.of(null))
    }
}
