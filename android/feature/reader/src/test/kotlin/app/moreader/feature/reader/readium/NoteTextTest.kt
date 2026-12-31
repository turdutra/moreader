package app.moreader.feature.reader.readium

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/** What Readium finds behind a note reference, as the reader shows it. */
@RunWith(RobolectricTestRunner::class)
class NoteTextTest {
    @Test fun `paragraphs are lines, without markup or the arrow back`() {
        val html = "<p>First <i>line</i> &amp; more.</p>\n<p>Second line. <a href=\"ch1.xhtml#r1\">\u21a9\ufe0e</a></p>"
        assertEquals("First line & more.\nSecond line.", noteText(html))
    }

    @Test fun `the number of the note alone, or a whole chapter, is not a note`() {
        assertNull(noteText("1"))
        assertNull(noteText("""<a href="ch1.xhtml#r1">12.</a>"""))
        assertNull(noteText("<p>${"word ".repeat(2_000)}</p>"))
    }
}
