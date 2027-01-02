package app.moreader.feature.reader.readium

import app.moreader.feature.reader.VoiceSentence
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** When the page is turned under the voice. */
@OptIn(ExperimentalCoroutinesApi::class)
class VoiceTurnsTest {
    private val sentence = VoiceSentence("c.xhtml", 0.0, "0123456789".repeat(10), start = 10.0, end = 20.0)

    private var seconds = 10.0
    private val went = mutableListOf<Int>()

    /** Pages of [PAGE] characters; [page] is on screen. */
    private var page = 0

    private fun seen(): Seen {
        val from = (page * PAGE).coerceAtMost(100)
        val to = (from + PAGE).coerceAtMost(100)
        return if (from < to) Seen(from, to) else Seen(0, 0)
    }

    private fun goTo(at: Int) {
        went += at
        page = at / PAGE
    }

    @Test fun `the voice is at a character by how far into its time it is`() {
        assertEquals(0, spokenChar(9.0, sentence))
        assertEquals(40, spokenChar(14.0, sentence))
        assertEquals(99, spokenChar(25.0, sentence))
    }

    @Test fun `a sentence over three pages turns at each break, and not before`() =
        runTest {
            val job = launch { keepInSight(sentence, { seconds }, { seen() }, ::goTo) }
            runCurrent()
            seconds = 13.9
            advanceTimeBy(1_000)
            assertTrue("on the page, so nothing moves", went.isEmpty())
            seconds = 14.0
            advanceTimeBy(1_000)
            assertEquals(listOf(40), went)
            seconds = 18.0
            advanceTimeBy(1_000)
            assertEquals(listOf(40, 80), went)
            job.cancel()
        }

    @Test fun `a page that was elsewhere is gone to, once`() =
        runTest {
            page = 7
            val job = launch { keepInSight(sentence, { seconds }, { seen() }, ::goTo) }
            advanceTimeBy(2_000)
            assertEquals(listOf(0), went)
            job.cancel()
        }

    @Test fun `when going does not bring the words there it is not tried again`() =
        runTest {
            val job = launch { keepInSight(sentence, { seconds }, { null }, { went += it }) }
            advanceTimeBy(10_000)
            assertEquals(listOf(0), went)
            assertFalse(job.isActive)
        }

    @Test fun `an old sentence moves nothing`() =
        runTest {
            page = 7
            seconds = 60.0
            keepInSight(sentence, { seconds }, { seen() }, ::goTo)
            assertTrue(went.isEmpty())
        }

    @Test fun `what is gone to is the rest of the sentence, told by what is before it`() {
        val rest = sentence.copy(before = "Then. ").restFrom(40)
        assertEquals(sentence.text.substring(40), rest.text)
        assertTrue(rest.before.endsWith("6789"))
        assertEquals(sentence, sentence.restFrom(0))
        assertEquals(Seen(3, 9), seenOf("\"3 9\""))
        assertNull(seenOf("\"\""))
        assertNull(seenOf(null))
    }

    private companion object {
        const val PAGE = 40
    }
}
