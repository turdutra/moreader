package app.moreader.feature.reader.pdf

import app.moreader.feature.reader.locator.BookPosition
import app.moreader.feature.reader.marks.HighlightColor
import app.moreader.feature.reader.marks.ReaderMark
import kotlinx.coroutines.test.runTest
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class PdfMarksTest {
    private fun json(text: String) = Json.parseToJsonElement(text) as JsonObject

    private fun mark(locator: JsonObject) = ReaderMark("m", true, locator, HighlightColor.Green, null)

    @Test
    fun `a highlight is written as the web writes it`() {
        // `annotationLocator` of `PdfReader.svelte` for page 3 of 10.
        assertEquals(
            json(
                """{"href":"pdf","type":"application/pdf","locations":{"progression":0.5,"totalProgression":0.25,"position":3},
                "text":{"before":"a ","highlight":"words","after":" b"}}""",
            ),
            highlightLocator(2, 10, PageQuote("a ", "words", " b", 0.5)),
        )
    }

    @Test
    fun `a highlight of the web is drawn where its words stand on the page`() =
        runTest {
            val page = "first line\nthe words here\nand the words here again"
            val pages = FakePages(listOf("nothing", page))
            val locator =
                json(
                    """{"href":"pdf","locations":{"position":2,"progression":0.9},
                    "text":{"before":"and the","highlight":"words here","after":" again"}}""",
                )
            assertEquals(1 to listOf(PageBox(8f, 20f, 18f, 28f)), rectsOfMark(pages, mark(locator)))
        }

    @Test
    fun `a highlight over two lines has a rectangle for each`() =
        runTest {
            val pages = FakePages(listOf("one two\nthree four"))
            val locator = json("""{"href":"pdf","locations":{"position":1},"text":{"highlight":"two three"}}""")
            assertEquals(
                listOf(PageBox(4f, 0f, 7f, 8f), PageBox(0f, 10f, 5f, 18f)),
                rectsOfMark(pages, mark(locator))?.second,
            )
        }

    @Test
    fun `a highlight whose words are gone is not drawn`() =
        runTest {
            val locator = json("""{"href":"pdf","locations":{"position":1},"text":{"highlight":"elsewhere"}}""")
            assertNull(rectsOfMark(FakePages(listOf("here")), mark(locator)))
        }

    @Test
    fun `the selected one of the same words twice is the one stored`() =
        runTest {
            val page = "to be or\nnot to be"
            val second = FakePages.boxAt(page, page.lastIndexOf("to be"), 5)
            val locator = selectionLocator(FakePages(listOf(page)), 0, "to be", second)
            val position = requireNotNull(BookPosition.fromJson(locator))
            assertEquals(page.lastIndexOf("to be").toDouble() / page.length, position.progression!!, 1e-9)
            // And read back, it is drawn on the second one.
            assertEquals(listOf(second), rectsOfMark(FakePages(listOf(page)), mark(locator))?.second)
        }

    @Test
    fun `the place of a position, clamped into the book`() {
        assertEquals(4, pageOf(BookPosition.pdf(5, 10), 10))
        assertEquals(2, pageOf(BookPosition.pdf(9, 10), 3))
        assertEquals(4, pageOf(BookPosition("pdf", totalProgression = 0.5), 10))
        assertNull(pageOf(BookPosition("chapter.xhtml", position = 2), 10))
    }

    @Test
    fun `a spoken sentence comes back as it went`() {
        val spans = listOf(Span(1, 5, 20), Span(2, 0, 7))
        assertEquals(spans, spansOf(sentenceJson(spans)))
        assertEquals(emptyList<Span>(), spansOf(null))
    }
}
