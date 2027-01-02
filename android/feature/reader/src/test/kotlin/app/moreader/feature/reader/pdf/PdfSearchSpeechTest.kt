package app.moreader.feature.reader.pdf

import app.moreader.feature.reader.marks.SearchState
import app.moreader.feature.reader.speech.SpokenSentence
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.runTest
import kotlinx.serialization.json.JsonObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.Locale

class PdfSearchSpeechTest {
    @Test
    fun `search says what it found as it goes, with the words around each hit`() =
        runTest {
            val texts = List(20) { if (it == 1 || it == 18) "A needle\nin the hay" else "only hay" }
            val pages = FakePages(texts)
            val reports = mutableListOf<SearchState>()
            searchPdf(pages, "Needle", { "Page ${it + 1}" }) { reports += it }
            assertEquals(listOf(0..7, 8..15, 16..19), pages.searched)
            // The first batch was shown while the rest was still searched.
            assertTrue(reports.any { it.running && it.hits.size == 1 })
            val last = reports.last()
            assertEquals(false, last.running)
            assertEquals(listOf("Page 2", "Page 19"), last.hits.map { it.chapter })
            assertEquals("needle", last.hits.first().match)
            assertEquals("A ", last.hits.first().before)
            assertEquals(" in the hay", last.hits.first().after)
        }

    @Test
    fun `a search that cannot be made says so`() =
        runTest {
            val pages = FakePages(listOf("a")).apply { fail = IllegalStateException() }
            val reports = mutableListOf<SearchState>()
            searchPdf(pages, "ab", { "" }) { reports += it }
            assertTrue(reports.last().failed)
        }

    private val book =
        FakePages(
            listOf(
                "First one. This sentence goes on",
                "over the border. Second page.",
                "",
                "The end.",
            ),
        )

    @Test
    fun `a sentence over the page border is read once and whole`() =
        runTest {
            val first = blockOf(book, 0, Locale.ENGLISH)
            assertEquals(listOf("First one.", "This sentence goes on over the border."), first.map { it.spoken })
            assertEquals(listOf(Span(0, 11, 32), Span(1, 0, 16)), first.last().spans)
            assertEquals(listOf("Second page."), blockOf(book, 1, Locale.ENGLISH).map { it.spoken })
            // Starting on the page reads all that is on it.
            assertEquals(
                listOf("over the border.", "Second page."),
                blockOf(book, 1, Locale.ENGLISH, fromHere = true).map { it.spoken },
            )
        }

    @Test
    fun `reading goes from page to page, past a page without words, and ends`() =
        runTest(UnconfinedTestDispatcher()) {
            val blocks = mutableListOf<Pair<Int, List<String>>>()
            val marked = mutableListOf<JsonObject?>()
            val source =
                PdfSpeechSource(
                    book,
                    1,
                    Locale.ENGLISH,
                    this,
                    { request, block -> blocks += request to block.map(SpokenSentence::text) },
                    { marked += it },
                )
            source.start(1)
            source.mark("1")
            source.next(2)
            source.next(3)
            source.previous(4)
            source.stop()
            assertEquals(
                listOf(
                    1 to listOf("over the border.", "Second page."),
                    2 to listOf("The end."),
                    3 to emptyList(),
                    4 to listOf("Second page."),
                ),
                blocks,
            )
            assertEquals(listOf(Span(1, 17, 29)), spansOf(marked.first()))
            assertEquals(null, marked.last())
        }
}
