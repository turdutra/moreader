package app.moreader.instep

import app.moreader.data.api.SentenceChapterDto
import app.moreader.data.api.SentenceDto
import app.moreader.data.instep.at
import app.moreader.data.instep.firstFrom
import app.moreader.data.instep.holding
import app.moreader.data.instep.isSure
import app.moreader.data.instep.spoken
import app.moreader.data.instep.startAfter
import app.moreader.feature.reader.VoiceSentence
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class VoiceTimelineTest {
    private val sentences =
        SentenceChapterDto(
            chapter = 1,
            href = "c.xhtml",
            length = 200,
            sentences =
                listOf(
                    SentenceDto(10.0, 14.0, offset = 0, length = 20, text = "The clock struck one."),
                    SentenceDto(14.0, 15.0, offset = 21, length = 4, text = "Yes."),
                    SentenceDto(15.0, 18.0, offset = 26, length = 20, text = "He went out at last."),
                    // A sentence the aligner did not find lies between.
                    SentenceDto(30.0, 31.0, offset = 100, length = 4, text = "Yes."),
                ),
        ).spoken()

    @Test fun `the sentence of a second, held over a short pause and dropped in a long one`() {
        assertNull(sentences.at(9.9))
        assertEquals("The clock struck one.", sentences.at(10.0)?.sentence?.text)
        assertEquals("Yes.", sentences.at(14.5)?.sentence?.text)
        assertEquals("He went out at last.", sentences.at(20.9)?.sentence?.text)
        assertNull(sentences.at(21.5))
        assertEquals(30.0, sentences.at(30.0)?.start)
    }

    @Test fun `when the next sentence starts`() {
        assertEquals(10.0, sentences.startAfter(0.0))
        assertEquals(14.0, sentences.startAfter(10.0))
        assertEquals(30.0, sentences.startAfter(20.0))
        assertNull(sentences.startAfter(30.0))
    }

    @Test fun `a sentence is told apart by its neighbours, and a short one without any is not marked`() {
        val short = sentences[1].sentence
        assertEquals("The clock struck one. ", short.before)
        assertEquals(" He went out at last.", short.after)
        assertTrue(short.isSure())
        val alone = sentences[3].sentence
        assertEquals("", alone.before)
        assertFalse(alone.isSure())
        assertEquals(0.5, alone.progression, 0.0001)
    }

    @Test fun `the first sentence from a place on the page`() {
        assertEquals("The clock struck one.", sentences.firstFrom(0.0)?.sentence?.text)
        assertEquals("He went out at last.", sentences.firstFrom(0.12)?.sentence?.text)
        assertNull(sentences.firstFrom(0.9))
    }

    @Test fun `the selected word finds its sentence by what stands around it`() {
        assertEquals(30.0, sentences.holding("Yes", "", "", 0.5)?.start)
        assertEquals(14.0, sentences.holding("Yes", "struck one. ", ". He went", 0.5)?.start)
        assertEquals(15.0, sentences.holding("went", "He ", " out", 0.0)?.start)
        assertNull(sentences.holding("absent", "", "", 0.0))
    }

    @Test fun `a sentence without words is not marked, whatever stands beside it`() {
        assertFalse(VoiceSentence("c.xhtml", 0.0, "", before = "Before it. ").isSure())
        assertFalse(VoiceSentence("c.xhtml", 0.0, " ".repeat(40)).isSure())
        assertTrue(VoiceSentence("c.xhtml", 0.0, "Yes.", before = "Before it. ").isSure())
    }
}
