package app.moreader.feature.reader

import app.moreader.feature.reader.locator.BookPosition
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The way back after a jump. */
class ReaderSessionTest {
    private fun at(fraction: Double) = BookPosition("ch1.xhtml", totalProgression = fraction)

    private var turns = 0
    private val session = ReaderSession(BookFormat.Epub, "A Book").apply { userTurn = { turns++ } }

    /** The engine moved, and says where to. */
    private fun jumpTo(fraction: Double) {
        session.jump()
        session.position = at(fraction)
    }

    @Test fun `the way back is the place jumped from, also after turning pages`() {
        session.position = at(0.1)
        jumpTo(0.5)
        assertTrue(session.justJumped)
        session.handle(PageAction.Next)
        session.position = at(0.51)
        assertFalse(session.justJumped)
        assertEquals(at(0.1), session.wayBack())
        assertNull("used up", session.wayBack())
    }

    @Test fun `trying again keeps the first place, reading there does not`() {
        session.position = at(0.1)
        jumpTo(0.5)
        jumpTo(0.6)
        assertEquals(at(0.1), session.jumpedFrom)
        session.turned()
        session.position = at(0.61)
        jumpTo(0.9)
        assertEquals(at(0.61), session.jumpedFrom)
    }

    @Test fun `showing the bars is not reading on`() {
        session.position = at(0.1)
        jumpTo(0.5)
        session.handle(PageAction.ToggleChrome)
        assertTrue(session.justJumped)
        assertEquals("only the jump", 1, turns)
    }

    @Test fun `from a clipping that was visited the way back is the saved place`() {
        session.position = at(0.8)
        session.visitedFrom = at(0.2)
        jumpTo(0.5)
        assertEquals(at(0.2), session.jumpedFrom)
    }

    @Test fun `before the book shows its first page there is no way back`() {
        session.jump()
        assertNull(session.jumpedFrom)
        assertFalse(session.justJumped)
    }

    @Test fun `a link shows its note and stays, or goes there and keeps the way back`() {
        session.position = at(0.3)
        session.followed(BookNote("A note.", go = null))
        assertEquals("A note.", session.note?.text)
        assertNull(session.jumpedFrom)
        session.followed(null)
        assertNull(session.note)
        assertEquals(at(0.3), session.jumpedFrom)
    }

    @Test fun `only a page left by turning counts as turned`() {
        session.showed("a", words = 10, screen = null, scrolled = false)
        assertFalse("the page it opened at", session.page!!.turned)
        session.handle(PageAction.Next)
        session.showed("b", words = 10, screen = null, scrolled = false)
        assertTrue(session.page!!.turned)
        session.showed("b", words = 12, screen = null, scrolled = false)
        assertTrue("a second look", session.page!!.turned)
        session.jump()
        session.showed("c", words = 10, screen = null, scrolled = false)
        assertFalse(session.page!!.turned)
        session.showedPage(3, 10)
        assertEquals(7, session.page!!.bookLeft)
    }

    @Test fun `going back is the user's own move, so the voice lets go`() {
        session.position = at(0.1)
        jumpTo(0.5)
        assertEquals(1, turns)
        session.wayBack()
        assertEquals(2, turns)
        session.wayBack()
        assertEquals("there is nowhere to go", 2, turns)
    }
}
