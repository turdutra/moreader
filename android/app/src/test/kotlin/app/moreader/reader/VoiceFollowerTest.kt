package app.moreader.reader

import app.moreader.audio.PlayerStatus
import app.moreader.audio.PlayerUiState
import app.moreader.data.api.SentenceChapterDto
import app.moreader.data.api.SentenceDto
import app.moreader.data.instep.InStepAnchor
import app.moreader.data.instep.InStepMap
import app.moreader.data.instep.VoiceBook
import app.moreader.data.instep.VoiceSource
import app.moreader.data.instep.spoken
import app.moreader.feature.reader.locator.BookPosition
import app.moreader.support.FakePlayback
import app.moreader.ui.reader.VoiceFollower
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class VoiceFollowerTest {
    private val player = FakePlayback()
    private val saved = mutableListOf<BookPosition>()

    private fun chapter(
        index: Int,
        start: Double,
    ) = SentenceChapterDto(
        chapter = index,
        href = "c$index.xhtml",
        length = 100,
        sentences =
            listOf(
                SentenceDto(start, start + 5, 0, 30, "The first sentence of it, $index."),
                SentenceDto(start + 5, start + 10, 50, 30, "The second sentence of it, $index."),
            ),
    ).spoken()

    private val book =
        VoiceBook(
            audioId = 2,
            map =
                InStepMap(
                    anchors =
                        listOf(
                            InStepAnchor(10.0, 0, 0.0),
                            InStepAnchor(20.0, 0, 1.0),
                            InStepAnchor(100.0, 1, 0.0),
                            InStepAnchor(110.0, 1, 1.0),
                        ),
                    chapters = listOf("c0.xhtml", "c1.xhtml"),
                    titles = emptyList(),
                ),
        ) { if (it == 0) chapter(0, 10.0) else chapter(1, 100.0) }

    private fun TestScope.follower(firstPage: suspend () -> Unit = {}): VoiceFollower {
        val follower =
            VoiceFollower(
                1,
                backgroundScope,
                object : VoiceSource {
                    override suspend fun open(ebookId: Long) = book
                },
                player,
                saved::add,
                firstPage,
                { testScheduler.currentTime },
            )
        follower.opened { href, progression -> BookPosition(href, progression = progression) }
        follower.allow(true)
        runCurrent()
        return follower
    }

    private fun TestScope.playing(
        seconds: Double,
        playing: Boolean = true,
        item: Long = 2,
    ) {
        player.mutable.value =
            PlayerUiState(itemId = item, status = PlayerStatus.Ready, playing = playing, positionS = seconds, speed = 1.5f)
        advanceTimeBy(300)
        runCurrent()
    }

    @Test fun `listening starts at the first sentence on the page, and the sentences and places follow the seconds`() =
        runTest {
            val follower = follower()
            assertTrue(follower.state.value.offered)
            assertFalse(follower.state.value.on)
            follower.listen(BookPosition("c0.xhtml", progression = 0.2))
            runCurrent()
            assertEquals(listOf("playFrom 2 15.0"), player.calls)
            playing(15.0)
            assertEquals(
                "The second sentence of it, 0.",
                follower.state.value.sentence
                    ?.text,
            )
            assertEquals(1.5f, follower.state.value.speed)
            assertEquals(listOf(0.5), saved.map { it.progression })
            // The same sentence is not saved again; the next chapter is another file.
            playing(16.0)
            playing(101.0)
            assertEquals(
                "c1.xhtml",
                follower.state.value.sentence
                    ?.href,
            )
            assertEquals(listOf("c0.xhtml", "c1.xhtml"), saved.map { it.href })
        }

    @Test fun `a turn by hand lets go until back to the voice`() =
        runTest {
            val follower = follower()
            follower.listen(BookPosition("c0.xhtml", progression = 0.0))
            runCurrent()
            playing(11.0)
            follower.letGo()
            playing(16.0)
            assertFalse(follower.state.value.following)
            assertEquals(1, saved.size)
            follower.back()
            playing(16.0)
            assertTrue(follower.state.value.following)
            assertEquals(2, saved.size)
        }

    @Test fun `a paused player saves nothing, and another book ends listening`() =
        runTest {
            val follower = follower()
            follower.listen(BookPosition("c0.xhtml", progression = 0.0))
            runCurrent()
            playing(11.0, playing = false)
            assertTrue(saved.isEmpty())
            playing(11.0, item = 9)
            assertFalse(follower.state.value.on)
            assertTrue(follower.state.value.offered)
            assertNull(follower.state.value.sentence)
        }

    @Test fun `a sentence is marked when it starts, not at the next look`() =
        runTest {
            val follower = follower()
            follower.listen(BookPosition("c0.xhtml", progression = 0.0))
            runCurrent()
            // One and a half seconds of the book in each second: the second sentence, at 15, starts after 2 s and two thirds.
            player.clock = { 11.0 + testScheduler.currentTime / 1000.0 * 1.5 }
            player.mutable.value =
                PlayerUiState(itemId = 2, status = PlayerStatus.Ready, playing = true, positionS = 11.0, speed = 1.5f)

            fun marked() =
                follower.state.value.sentence
                    ?.text
            advanceTimeBy(2_660)
            runCurrent()
            assertEquals("The first sentence of it, 0.", marked())
            advanceTimeBy(20)
            runCurrent()
            assertEquals("The second sentence of it, 0.", marked())
        }

    @Test fun `a player that stands still is not looked at, and is heard when it is moved or goes on`() =
        runTest {
            val follower = follower()
            follower.listen(BookPosition("c0.xhtml", progression = 0.0))
            runCurrent()
            playing(11.0, playing = false)
            val before = player.looks
            advanceTimeBy(60_000)
            assertEquals(before, player.looks)
            playing(16.0, playing = false)
            assertEquals(
                "The second sentence of it, 0.",
                follower.state.value.sentence
                    ?.text,
            )
            playing(11.0)
            advanceTimeBy(1_000)
            assertEquals(1, saved.size)
            assertTrue("${player.looks - before} looks", player.looks - before >= 5)
        }

    @Test fun `the sentences wait for the first page`() =
        runTest {
            val page = CompletableDeferred<Unit>()
            val follower = follower(firstPage = { page.await() })
            assertFalse(follower.state.value.offered)
            page.complete(Unit)
            runCurrent()
            assertTrue(follower.state.value.offered)
        }

    @Test fun `a book whose audiobook already plays is followed at once, and stop pauses`() =
        runTest {
            player.mutable.value = PlayerUiState(itemId = 2, status = PlayerStatus.Ready, playing = true, positionS = 12.0)
            val follower = follower()
            advanceTimeBy(300)
            runCurrent()
            assertTrue(follower.state.value.following)
            assertEquals(1, saved.size)
            follower.stop()
            assertEquals(listOf("pause"), player.calls)
            assertFalse(follower.state.value.on)
        }

    @Test fun `just looking offers nothing`() =
        runTest {
            val follower = follower()
            follower.allow(false)
            assertFalse(follower.state.value.offered)
            follower.allow(true)
            runCurrent()
            assertTrue(follower.state.value.offered)
        }

    @Test fun `from the selected words`() =
        runTest {
            val follower = follower()
            follower.listenFrom("second", "The ", " sentence", BookPosition("c0.xhtml", progression = 0.0))
            runCurrent()
            assertEquals(listOf("playFrom 2 15.0"), player.calls)
        }

    @Test fun `a visit to a moment of the audiobook keeps no place in the text`() =
        runTest {
            val follower = follower()
            follower.listen(BookPosition("c0.xhtml", progression = 0.0))
            runCurrent()
            playing(101.0)
            assertEquals(listOf("c1.xhtml"), saved.map { it.href })
            // From the book's clippings, with the reader under them: the moment plays, and nobody reads there (ADR 0023).
            player.mutable.value = player.state.value.copy(positionS = 11.0, visitReturnS = 101.0)
            advanceTimeBy(1_000)
            runCurrent()
            assertEquals(listOf("c1.xhtml"), saved.map { it.href })
            // "Back to where I was": the voice is followed again.
            player.mutable.value = player.state.value.copy(positionS = 106.0, visitReturnS = null)
            advanceTimeBy(1_000)
            runCurrent()
            assertEquals(listOf("c1.xhtml", "c1.xhtml"), saved.map { it.href })
        }

    @Test fun `a moment that plays while the book is opened is not followed`() =
        runTest {
            player.mutable.value =
                PlayerUiState(itemId = 2, status = PlayerStatus.Ready, playing = true, positionS = 12.0, visitReturnS = 101.0)
            val follower = follower()
            advanceTimeBy(1_000)
            runCurrent()
            assertFalse(follower.state.value.on)
            assertTrue(saved.isEmpty())
        }

    @Test fun `an audiobook that already plays does not take the page from who has turned one`() =
        runTest {
            player.mutable.value = PlayerUiState(itemId = 2, status = PlayerStatus.Ready, playing = true, positionS = 12.0)
            val page = CompletableDeferred<Unit>()
            val follower = follower(firstPage = { page.await() })
            follower.letGo()
            page.complete(Unit)
            advanceTimeBy(1_000)
            runCurrent()
            assertTrue("the way to the voice is offered", follower.state.value.on)
            assertFalse(follower.state.value.following)
            assertTrue(saved.isEmpty())
            follower.back()
            advanceTimeBy(1_000)
            runCurrent()
            assertEquals(1, saved.size)
        }
}
