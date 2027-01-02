package app.moreader.feature.reader.pdf

import android.os.DeadObjectException
import app.moreader.feature.reader.BookFormat
import app.moreader.feature.reader.PageAction
import app.moreader.feature.reader.ReaderSession
import app.moreader.feature.reader.locator.BookPosition
import app.moreader.feature.reader.marks.HighlightColor
import app.moreader.feature.reader.marks.ReaderMark
import app.moreader.feature.reader.web.TocEntry
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class PdfReaderControllerTest {
    private val session = ReaderSession(BookFormat.Pdf, "Book")
    private val screen = FakeScreen()
    private val saved = mutableListOf<BookPosition>()
    private val died = mutableListOf<Throwable>()
    private val pages = FakePages(List(10) { "Page number $it.\nSome words here." })

    private fun TestScope.controller(start: BookPosition? = BookPosition.pdf(3, 10)) =
        PdfReaderController(screen, pages, session, this, start, { saved += it }, { "Page ${it + 1}" }, { died += it })
            .also { session.commands = it }

    private fun PdfReaderController.show(page: Int) =
        viewport(listOf(ShownPage(page, 0f, 900f), ShownPage(page + 1, 900f, 1800f)), 1000)

    private fun highlight(page: Int) =
        ReaderMark(
            "h",
            true,
            highlightLocator(page, 10, PageQuote("", "Some words", "", 0.5)),
            HighlightColor.Blue,
            null,
        )

    @Test
    fun `the book opens at the saved page and only a move is saved`() =
        runTest {
            val controller = controller()
            controller.loaded()
            assertEquals(listOf("page 2"), screen.calls)
            controller.show(0)
            assertNull(session.position)
            controller.show(2)
            assertEquals("3 / 10", session.pageLabel)
            assertEquals(emptyList<BookPosition>(), saved)
            controller.next()
            controller.show(3)
            assertEquals(listOf(BookPosition.pdf(4, 10)), saved)
        }

    @Test
    fun `the time spent on a page is told apart by how the page was reached`() =
        runTest {
            val controller = controller()
            controller.loaded()
            controller.show(2)
            assertEquals("3", session.page?.key)
            assertEquals(7, session.page?.bookLeft)
            assertEquals("where the book opened", false, session.page?.turned)
            session.handle(PageAction.Next)
            controller.show(3)
            assertEquals("a tap", "4" to true, session.page?.let { it.key to it.turned })
            controller.moved()
            controller.show(4)
            assertEquals("scrolled", "5" to true, session.page?.let { it.key to it.turned })
            session.jump()
            controller.goToFraction(1f)
            controller.show(9)
            assertEquals("the slider", "10" to false, session.page?.let { it.key to it.turned })
        }

    @Test
    fun `contents give the chapter, and an entry, the slider and a position lead to their pages`() =
        runTest {
            val controller = controller(null)
            controller.show(0)
            controller.contents(listOf(TocEntry("A", "x.pdf#page=1", listOf(TocEntry("B", "x.pdf#page=3", emptyList())))))
            controller.goToFraction(0.5f)
            controller.goTo(
                session.toc
                    .first()
                    .children
                    .first(),
            )
            controller.goTo(BookPosition.pdf(9, 10))
            assertEquals(listOf("page 4", "page 2", "page 8"), screen.calls)
            controller.show(8)
            assertEquals("B", session.chapter)
        }

    @Test
    fun `a highlight is painted, and a tap on it opens it`() =
        runTest {
            val controller = controller(null)
            controller.show(0)
            controller.showMarks(listOf(highlight(0)))
            advanceUntilIdle()
            val area = screen.painted.single()
            assertEquals(0, area.page)
            assertEquals(0x667bb8f5, area.color)
            controller.tapped(500f, 1000f, PagePoint(0, area.box.left + 1, area.box.top + 1))
            assertEquals("h", session.tappedMark)
        }

    @Test
    fun `hundreds of highlights read each page once and are drawn a few times, not once for each`() =
        runTest {
            val controller = controller(null)
            controller.show(0)
            controller.showMarks(List(200) { highlight(it % 10).copy(id = "h$it") })
            advanceUntilIdle()
            assertEquals(200, screen.painted.size)
            assertEquals((0..9).toList(), pages.read.sorted())
            // As it was asked for, each of the two pages that can be seen, and the rest together.
            assertEquals(4, screen.paints)
        }

    @Test
    fun `a tap at the sides turns, in the middle it shows the bars, on a link neither`() =
        runTest {
            pages.links = mapOf(2 to listOf(PageLink(listOf(PageBox(0f, 0f, 50f, 50f)), page = 7)))
            val controller = controller()
            controller.show(2)
            advanceUntilIdle()
            controller.tapped(990f, 1000f, null)
            assertEquals(listOf("page 3"), screen.calls)
            session.chromeVisible = false
            controller.tapped(500f, 1000f, null)
            assertEquals(true, session.chromeVisible)
            controller.show(2)
            screen.calls.clear()
            controller.tapped(990f, 1000f, PagePoint(2, 10f, 10f))
            assertEquals(emptyList<String>(), screen.calls)
            // The view goes there itself; the way back is kept.
            assertEquals(BookPosition.pdf(4, 10), session.jumpedFrom)
        }

    @Test
    fun `a selection becomes ours with its place, and a tap drops it`() =
        runTest {
            val controller = controller(null)
            controller.show(0)
            controller.selected(0, "Some words", FakePages.boxAt("Page number 0.\nSome words here.", 15, 10), lowerHalf = true)
            advanceUntilIdle()
            assertEquals("Some words", session.selection?.text)
            assertEquals(true, session.selection?.lowerHalf)
            assertEquals(1, BookPosition.fromJson(session.selection?.locator)?.position)
            controller.tapped(990f, 1000f, null)
            assertNull(session.selection)
            assertEquals(listOf("clear"), screen.calls)
        }

    @Test
    fun `the pages turn with the voice`() =
        runTest {
            val controller = controller(null)
            controller.show(0)
            controller.showSentence(sentenceJson(listOf(Span(0, 15, 25))))
            advanceUntilIdle()
            assertEquals(emptyList<String>(), screen.calls)
            controller.showSentence(sentenceJson(listOf(Span(4, 15, 25))))
            advanceUntilIdle()
            assertEquals(listOf("page 4", "to 4 0,10"), screen.calls)
            assertEquals(4, screen.painted.single().page)
            controller.showSentence(null)
            assertEquals(emptyList<Painted>(), screen.painted)
        }

    @Test
    fun `a hit is shown on its page and goes when the search ends`() =
        runTest {
            val controller = controller(null)
            controller.show(0)
            controller.search("words")
            advanceUntilIdle()
            assertEquals(10, session.search.hits.size)
            controller.showHit(session.search.hits[3])
            advanceUntilIdle()
            assertEquals(3, screen.painted.single().page)
            controller.clearSearch()
            assertEquals(emptyList<Painted>(), screen.painted)
        }

    @Test
    fun `the death of the parsing process is told`() =
        runTest {
            val controller = controller(null)
            controller.show(0)
            pages.fail = DeadObjectException()
            controller.showMarks(listOf(highlight(0)))
            advanceUntilIdle()
            assertEquals(1, died.size)
        }
}
