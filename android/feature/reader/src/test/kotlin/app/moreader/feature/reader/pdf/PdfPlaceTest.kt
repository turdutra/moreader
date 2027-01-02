package app.moreader.feature.reader.pdf

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class PdfPlaceTest {
    private fun shown(vararg pages: Pair<Int, Float>) = pages.map { (page, top) -> ShownPage(page, top, top + 100f) }

    @Test
    fun `the page the view shows most is the current one`() {
        assertEquals(1, currentPage(shown(0 to -80f, 1 to 30f), 200))
        assertEquals(0, currentPage(shown(0 to 0f, 1 to 100f), 200))
    }

    @Test
    fun `nothing is said before the page the book opens at is there`() {
        val place = PlaceTracker(7)
        assertNull(place.saw(shown(0 to 0f), 100))
        place.moved()
        assertNull(place.saw(shown(0 to 0f), 100))
        assertEquals(7, place.saw(shown(7 to 0f, 8 to 100f), 100))
    }

    @Test
    fun `a page that was asked for stays while it is on screen, until a finger moves`() {
        val place = PlaceTracker(0)
        assertEquals(0, place.saw(shown(0 to 0f, 1 to 100f, 2 to 200f), 300))
        // The last page never comes to the top of a wide screen.
        place.goTo(2)
        assertEquals(2, place.saw(shown(0 to 0f, 1 to 100f, 2 to 200f), 300))
        place.moved()
        assertEquals(0, place.saw(shown(0 to 0f, 1 to 100f, 2 to 200f), 300))
    }

    @Test
    fun `a page that scrolled away is not clung to`() {
        val place = PlaceTracker(0)
        place.saw(shown(0 to 0f), 100)
        assertEquals(4, place.saw(shown(4 to 0f), 100))
    }

    @Test
    fun `contents links and the chapter a page is in`() {
        assertEquals(2, pageOfLink("publication.pdf#page=3"))
        assertNull(pageOfLink("publication.pdf"))
        val chapters = listOf(ChapterStart("One", 0), ChapterStart("Two", 4))
        assertEquals("One", chapterAt(chapters, 3))
        assertEquals("Two", chapterAt(chapters, 4))
        assertNull(chapterAt(emptyList(), 4))
    }
}
