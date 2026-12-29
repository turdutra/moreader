package app.moreader.outbox

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import app.moreader.data.api.ApiException
import app.moreader.data.api.BadResponseException
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.outbox.GivenUp
import app.moreader.data.outbox.Outbox
import app.moreader.data.outbox.OutboxGroup
import app.moreader.data.outbox.OutboxHandler
import app.moreader.data.outbox.OutboxOutcome
import app.moreader.data.outbox.OutboxTarget
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import java.io.IOException

/** One change the server fails on holds back only what needs it, and is given up after a month (ADR 0015, amendment 4). */
@RunWith(RobolectricTestRunner::class)
class OutboxLanesTest {
    private lateinit var db: MoreaderDatabase
    private lateinit var box: Outbox
    private lateinit var givenUp: GivenUp
    private var now = 1_000_000_000_000L
    private val seen = mutableListOf<String>()

    /** What the server says to a payload; everything else is taken. */
    private val answers = mutableMapOf<String, OutboxOutcome>()
    private var serverThere = true
    private var asked = 0

    @Before fun setUp() {
        db = MoreaderDatabase.inMemory(ApplicationProvider.getApplicationContext<Context>())
        givenUp = GivenUp(db.journal()) { now }
        box = Outbox(db.outbox(), clock = { now }, onGivenUp = givenUp::add)
    }

    @After fun tearDown() = db.close()

    private val handler = OutboxHandler { payload ->
        seen += payload
        answers[payload] ?: OutboxOutcome.Sent
    }

    private val target =
        OutboxTarget(
            1,
            7,
            KINDS.associateWith { handler },
            serverAnswers = {
                asked++
                serverThere
            },
        )

    private suspend fun queue(vararg rows: Pair<String, String>) = rows.forEach { (kind, payload) -> box.enqueue(1, 7, kind, payload) }

    private suspend fun waiting() = db.outbox().all(1, 7).map { it.payloadJson }

    @Test fun `a change the server fails on holds back its own lane and nothing else`() =
        runBlocking {
            queue(
                "review_put" to "bad review",
                "read_create" to "read",
                "collection_create" to "folder",
                "collection_works_add" to "books in it",
                "annotation_create" to "highlight",
                "clipping_create" to "quote",
                "hidden_add" to "hide",
                "settings_patch" to "language",
                "progress_put" to "page 5",
                "listening" to "a minute",
            )
            answers["bad review"] = OutboxOutcome.Failed

            val result = box.drain(target)

            assertEquals(listOf("bad review", "read"), waiting())
            assertEquals(8, result.sent)
            assertEquals("the read is not looked at before the review", now + Outbox.backoffMs(1), result.nextAttemptAt)
            assertEquals("not asked: the server did answer", 0, asked)

            seen.clear()
            now += Outbox.backoffMs(1)
            answers.clear()
            assertEquals(0, box.drain(target).waiting)
            assertEquals("in the order they were made", listOf("bad review", "read"), seen)
        }

    @Test fun `a quote waits for its highlight, a highlight for no quote`() =
        runBlocking {
            queue("clipping_create" to "quote 1", "annotation_create" to "highlight", "clipping_create" to "quote 2")
            answers["quote 1"] = OutboxOutcome.Failed
            box.drain(target)
            assertEquals(listOf("quote 1", "quote 2"), waiting())

            box.clear()
            queue("annotation_create" to "highlight", "clipping_create" to "quote")
            answers["highlight"] = OutboxOutcome.Failed
            box.drain(target)
            assertEquals(listOf("highlight", "quote"), waiting())
        }

    @Test fun `positions and listening time wait for no other`() =
        runBlocking {
            queue("progress_put" to "book 1", "progress_put" to "book 2", "listening" to "minute 1", "listening" to "minute 2")
            answers["book 1"] = OutboxOutcome.Failed
            answers["minute 1"] = OutboxOutcome.Failed
            box.drain(target)
            assertEquals(listOf("book 1", "minute 1"), waiting())
        }

    @Test fun `without an answer the server is asked whether it is there`() =
        runBlocking {
            queue("review_put" to "too slow", "collection_create" to "folder")
            answers["too slow"] = OutboxOutcome.NoAnswer
            box.drain(target)
            assertEquals("it is there: only this one failed", listOf("too slow"), waiting())
            assertEquals(1, asked)

            queue("collection_create" to "folder 2")
            serverThere = false
            seen.clear()
            val away = box.drain(target, ignoreBackoff = true)
            assertEquals("it is away: nothing else is tried", listOf("too slow"), seen)
            assertEquals(listOf("too slow", "folder 2"), waiting())
            assertEquals(now + Outbox.backoffMs(1), away.nextAttemptAt)
        }

    @Test fun `offline, the whole queue pauses for longer each time, and no row counts it as its failure`() =
        runBlocking {
            queue("review_put" to "review", "collection_create" to "folder", "progress_put" to "page 5")
            serverThere = false
            for (p in waiting()) answers[p] = OutboxOutcome.NoAnswer
            for (round in 1..4) {
                val result = box.drain(target)
                assertEquals("one request a round", round, seen.size)
                assertEquals(now + Outbox.backoffMs(round), result.nextAttemptAt)
                // What is changed meanwhile does not try either.
                queue("hidden_add" to "hide $round")
                assertEquals(result.nextAttemptAt, box.drain(target).nextAttemptAt)
                assertEquals(round, seen.size)
                now = result.nextAttemptAt!!
            }
            assertTrue(db.outbox().all(1, 7).all { it.attempts == 0 && it.firstFailedAt == null })

            answers.clear()
            assertEquals(0, box.drain(target).waiting)
        }

    @Test fun `a server that takes nothing ends the round, and one that fails on everything is not asked for all of it`() =
        runBlocking {
            queue("review_put" to "review", "collection_create" to "folder")
            answers["review"] = OutboxOutcome.Retry
            box.drain(target)
            assertEquals(listOf("review"), seen)
            assertEquals(0, asked)

            box.clear()
            seen.clear()
            repeat(20) {
                queue("listening" to "m$it")
                answers["m$it"] = OutboxOutcome.Failed
            }
            val result = box.drain(target)
            assertEquals(Outbox.MAX_FAILURES, seen.size)
            assertEquals(now + Outbox.backoffMs(1), result.nextAttemptAt)
        }

    @Test fun `what cannot be sent for its month of failures is given up, told, and holds nothing back any more`() =
        runBlocking {
            queue("review_put" to "bad", "review_put" to "good", "listening" to "minute", "progress_put" to "page 5")
            for (p in listOf("bad", "minute", "page 5")) answers[p] = OutboxOutcome.Failed
            repeat(Outbox.MIN_ATTEMPTS) { box.drain(target, ignoreBackoff = true) }
            assertEquals("tries alone do not end it", listOf("bad", "good", "minute", "page 5"), waiting())
            assertEquals(emptyMap<OutboxGroup, Int>(), givenUp.observe(1).first())

            now += Outbox.MAX_FAILING_MS
            val result = box.drain(target, ignoreBackoff = true)

            assertEquals(2, result.givenUp)
            assertEquals("a position waits as long as it takes", listOf("page 5"), waiting())
            assertTrue("good" in seen)
            assertEquals(mapOf(OutboxGroup.Listening to 1, OutboxGroup.Reviews to 1), givenUp.observe(1).first())
            assertEquals("another server's user is told nothing", emptyMap<OutboxGroup, Int>(), givenUp.observe(2).first())

            db.personal().wipeMirrors(1) // a resync
            assertEquals(2, givenUp.observe(1).first().size)
            givenUp.seen(1)
            assertEquals(emptyMap<OutboxGroup, Int>(), givenUp.observe(1).first())
        }

    @Test fun `neither months offline nor a clock that jumps ahead give a change up`() =
        runBlocking {
            queue("review_put" to "review")
            answers["review"] = OutboxOutcome.NoAnswer
            serverThere = false
            repeat(Outbox.MIN_ATTEMPTS + 1) {
                box.drain(target, ignoreBackoff = true)
                now += 10L * 24 * 60 * 60 * 1000
            }
            assertEquals(listOf("review"), waiting())

            serverThere = true
            box.drain(target, ignoreBackoff = true) // the first failure of its own
            now += 400L * 24 * 60 * 60 * 1000
            assertEquals(0, box.drain(target, ignoreBackoff = true).givenUp)
            answers.clear()
            assertEquals(0, box.drain(target, ignoreBackoff = true).waiting)
        }

    @Test fun `a clock that is put back does not make the queue wait for the old time`() =
        runBlocking {
            queue("review_put" to "review", "collection_create" to "folder")
            answers["review"] = OutboxOutcome.Failed
            answers["folder"] = OutboxOutcome.Retry
            box.drain(target)
            now -= 365L * 24 * 60 * 60 * 1000
            answers.clear()
            assertEquals(0, box.drain(target).waiting)
            assertNull(box.drain(target).nextAttemptAt)
        }

    @Test fun `what a failed request means`() {
        fun api(status: Int) = OutboxOutcome.of(ApiException(status, "x", "x"))
        for (status in listOf(400, 403, 404, 409, 413, 422)) assertEquals("$status", OutboxOutcome.Dropped, api(status))
        for (status in listOf(401, 429, 503, 507)) assertEquals("$status", OutboxOutcome.Retry, api(status))
        assertEquals(OutboxOutcome.Failed, api(500))
        assertEquals(OutboxOutcome.NoAnswer, api(408))
        assertEquals(OutboxOutcome.Failed, OutboxOutcome.of(BadResponseException("not JSON")))
        assertEquals(OutboxOutcome.NoAnswer, OutboxOutcome.of(IOException("timeout")))
    }

    private companion object {
        val KINDS =
            listOf(
                "review_put",
                "read_create",
                "collection_create",
                "collection_works_add",
                "annotation_create",
                "clipping_create",
                "hidden_add",
                "settings_patch",
                "progress_put",
                "listening",
            )
    }
}
