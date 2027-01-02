package app.moreader.feature.reader.pdf

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.Locale

class PdfTextTest {
    private fun found(
        page: String,
        highlight: String,
        before: String = "",
        after: String = "",
        progression: Double? = null,
    ): String? = findQuote(page, before, highlight, after, progression)?.let { page.substring(it) }

    @Test
    fun `runs of white space and line breaks do not matter`() {
        assertEquals("quick  brown\r\nfox", found("The quick  brown\r\nfox jumps", "quick brown fox"))
        // The web's pdf.js joins two lines without a space where PDFium writes one.
        assertEquals("brown\nfox", found("brown\nfox", "brownfox"))
    }

    @Test
    fun `a word broken at the end of a line is found whole and as written`() {
        assertEquals("exam-\r\nple", found("An exam-\r\nple of it", "example"))
        assertEquals("exam\u0002\r\nple", found("An exam\u0002\r\nple of it", "exam- ple"))
        assertEquals("exam\u00adple", found("An exam\u00adple", "example"))
    }

    @Test
    fun `a ligature is its letters, and the range stays on the ligature`() {
        assertEquals("ﬁnal oﬃce", found("The ﬁnal oﬃce.", "final office"))
        assertEquals("ﬁ", found("a ﬁ b", "fi"))
        assertEquals("final", found("The final word", "ﬁnal"))
    }

    @Test
    fun `of the same words twice the nearest to the progression wins`() {
        val page = "to be or not to be, that is it"
        assertEquals(0..4, findQuote(page, "", "to be", "", 0.0))
        assertEquals(13..17, findQuote(page, "", "to be", "", 0.6))
        // The context says more than the place.
        assertEquals(13..17, findQuote(page, "or not", "to be", "", 0.0))
    }

    @Test
    fun `words that are not there are not found`() {
        assertNull(findQuote("abc", "", "abd", "", null))
        assertNull(findQuote("abc", "", "  -  ", "", null))
        assertNull(findQuote("", "", "abc", "", null))
    }

    @Test
    fun `a quote has forty characters around it and where it starts`() {
        val page = "x".repeat(100) + "\r\nthe words\r\n" + "y".repeat(100)
        val range = requireNotNull(findQuote(page, "", "the words", "", null))
        val quote = quoteOf(page, range)
        assertEquals("the words", quote.highlight)
        assertEquals("x".repeat(39) + " ", quote.before)
        assertEquals(" " + "y".repeat(39), quote.after)
        assertEquals(102.0 / page.length, quote.progression, 1e-9)
    }

    @Test
    fun `the mark of a broken word is stored as a hyphen`() {
        assertEquals("exam- ple", cleanText("exam\u0002\r\nple"))
    }

    @Test
    fun `a selection that goes on over the page border keeps what is on its page`() {
        assertEquals("the end of", partOnPage("This is the end of", "the end of the next page"))
        assertEquals("all here", partOnPage("all here", "all here"))
    }

    @Test
    fun `the lines of a passage are searched one by one`() {
        val page = "one two\r\nthree exam\u0002\r\nple four"
        val range = page.indexOf("two")..page.indexOf("ple") + 2
        assertEquals(listOf(4 to "two", 9 to "three exam", 22 to "ple"), linesOf(page, range))
    }

    @Test
    fun `sentences are cut, lines joined and broken words said whole`() {
        val sentences = sentencesOf("It is an exam-\r\nple of text. Then a second\r\none, not ended", Locale.ENGLISH)
        assertEquals(listOf("It is an example of text.", "Then a second one, not ended"), sentences.map { it.spoken })
        assertEquals(listOf(true, false), sentences.map { it.finished })
    }

    @Test
    fun `a line that only numbers the page is not read`() {
        val sentences = sentencesOf("12\r\nThe text goes on and\r\n13", Locale.ENGLISH)
        assertEquals(listOf("The text goes on and"), sentences.map { it.spoken })
    }

    @Test
    fun `a sentence ends with its closing quote`() {
        assertTrue(sentencesOf("He said \"stop.\"", Locale.ENGLISH).single().finished)
    }
}
