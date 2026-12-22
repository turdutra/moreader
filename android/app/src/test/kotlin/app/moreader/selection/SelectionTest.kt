package app.moreader.selection

import app.moreader.ui.library.LibraryView
import app.moreader.ui.library.MAX_SELECTION
import app.moreader.ui.library.Selection
import app.moreader.ui.library.decodeIds
import app.moreader.ui.library.encodeIds
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SelectionTest {
    @Test fun `toggling selects and deselects, and taking the last one away ends it`() {
        val one = Selection().toggle(LibraryView.Books, 3)
        assertTrue(one.active)
        val two = one.toggle(LibraryView.Books, 5)
        assertEquals(listOf(3L, 5L), two.ids.toList())
        assertEquals(listOf(5L), two.toggle(LibraryView.Books, 3).ids.toList())
        assertFalse(one.toggle(LibraryView.Books, 3).active)
    }

    @Test fun `another view starts over, and a selection holds at most ten thousand`() {
        val books = Selection().toggle(LibraryView.Books, 3)
        assertEquals(setOf(3L), books.toggle(LibraryView.Series, 3).ids)
        val many = books.add(LibraryView.Books, (1L..20_000L).toList())
        assertEquals(MAX_SELECTION, many.ids.size)
        assertEquals(3L, many.ids.first())
    }

    @Test fun `the saved ids are small and come back in their order, phone books too`() {
        val ids = listOf(12L, 7L, -4L, 5_000_000_000L, 1L) + (100_000L until 110_000L)
        val bytes = encodeIds(ids)
        assertEquals(ids, decodeIds(bytes).toList())
        assertTrue("${bytes.size} bytes", bytes.size < 11_000)
    }
}
