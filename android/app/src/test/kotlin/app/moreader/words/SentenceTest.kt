package app.moreader.words

import app.moreader.data.words.MAX_SENTENCE
import app.moreader.data.words.sentenceAround
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class SentenceTest {
    @Test fun `only the sentence of the word`() {
        assertEquals(
            "The old lighthouse stood alone.",
            sentenceAround("It was late. The old ", "lighthouse", " stood alone. Nobody came.", "en"),
        )
    }

    @Test fun `line breaks of the markup are spaces`() {
        assertEquals("Um farol antigo.", sentenceAround("Fim.\n   Um ", "farol", "\n antigo. Outro.", "pt-BR"))
    }

    @Test fun `a word at the very end and one with no context`() {
        assertEquals("See the end.", sentenceAround("One. See the ", "end.", "", null))
        assertEquals("alone", sentenceAround("", "alone", "", null))
    }

    @Test fun `a sentence without end is cut around the word`() {
        val got = sentenceAround("a ".repeat(2_000), "needle", " b".repeat(2_000), "en")
        assertTrue(got.length <= MAX_SENTENCE)
        assertTrue("needle" in got)
    }
}
