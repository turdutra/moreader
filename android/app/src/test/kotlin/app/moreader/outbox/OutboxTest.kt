package app.moreader.outbox

import android.content.Context
import androidx.room.Room
import androidx.test.core.app.ApplicationProvider
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.outbox.Outbox
import app.moreader.data.outbox.OutboxHandler
import app.moreader.data.outbox.OutboxOutcome
import app.moreader.data.outbox.OutboxTarget
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/** The persistent queue: what stays, what goes, when it is tried again (a clock the test moves). */
@RunWith(RobolectricTestRunner::class)
class OutboxTest {
    @get:Rule val folder = TemporaryFolder()
    private val context: Context = ApplicationProvider.getApplicationContext()
    private lateinit var db: MoreaderDatabase
    private var now = 1_000_000L
    private val seen = mutableListOf<String>()
    private var answer: (String) -> OutboxOutcome = { OutboxOutcome.Sent }

    private val handler = OutboxHandler { payload ->
        seen += payload
        answer(payload)
    }

    private fun target(
        server: Long = 1,
        user: Long = 7,
    ) = OutboxTarget(server, user, mapOf("test" to handler))

    private fun outbox(maxPerKind: Int = 1000) = Outbox(db.outbox(), clock = { now }, maxPerKind = maxPerKind)

    @Before fun setUp() {
        db = MoreaderDatabase.inMemory(context)
    }

    @After fun tearDown() = db.close()

    @Test fun `a row that is sent is gone`() =
        runBlocking {
            val box = outbox()
            box.enqueue(1, 7, "test", "a")
            val result = box.drain(target())
            assertEquals(listOf("a"), seen)
            assertEquals(1, result.sent)
            assertEquals(0, result.waiting)
            assertNull(result.nextAttemptAt)
        }

    @Test fun `a failed row stays, waits for its backoff and is sent again unchanged`() =
        runBlocking {
            val box = outbox()
            box.enqueue(1, 7, "test", "a")
            answer = { OutboxOutcome.Retry }
            val first = box.drain(target())
            assertEquals(1, first.waiting)
            assertEquals(now + Outbox.backoffMs(1), first.nextAttemptAt)

            // before the backoff is over nothing is tried
            now += Outbox.backoffMs(1) - 1
            box.drain(target())
            assertEquals(listOf("a"), seen)

            answer = { OutboxOutcome.Sent }
            now += 1
            val later = box.drain(target())
            assertEquals(listOf("a", "a"), seen)
            assertEquals(0, later.waiting)
        }

    @Test fun `the network coming back skips the backoff`() =
        runBlocking {
            val box = outbox()
            box.enqueue(1, 7, "test", "a")
            answer = { OutboxOutcome.Retry }
            box.drain(target())
            answer = { OutboxOutcome.Sent }
            assertEquals(0, box.drain(target(), ignoreBackoff = true).waiting)
            assertEquals(listOf("a", "a"), seen)
        }

    @Test fun `the backoff doubles up to fifteen minutes`() {
        assertEquals(15_000L, Outbox.backoffMs(1))
        assertEquals(30_000L, Outbox.backoffMs(2))
        assertEquals(60_000L, Outbox.backoffMs(3))
        assertEquals(15L * 60 * 1000, Outbox.backoffMs(10))
        assertEquals(15L * 60 * 1000, Outbox.backoffMs(500))
    }

    @Test fun `a refusal drops the row, and a failure stops the round so later rows keep their place`() =
        runBlocking {
            val box = outbox()
            for (p in listOf("a", "bad", "b", "c")) box.enqueue(1, 7, "test", p)
            answer = {
                when (it) {
                    "bad" -> OutboxOutcome.Dropped
                    "b" -> OutboxOutcome.Retry
                    else -> OutboxOutcome.Sent
                }
            }
            val result = box.drain(target())
            assertEquals(listOf("a", "bad", "b"), seen) // "c" was not tried: b failed
            assertEquals(1, result.sent)
            assertEquals(1, result.dropped)
            assertEquals(2, result.waiting) // b (backing off) and c
            // c is due but b is not, and c may depend on b: nothing goes out until b may be tried again
            seen.clear()
            answer = { OutboxOutcome.Sent }
            box.drain(target())
            assertEquals(emptyList<String>(), seen)
            now += Outbox.backoffMs(1)
            box.drain(target())
            assertEquals(listOf("b", "c"), seen)
        }

    @Test fun `an exception counts as a failure`() =
        runBlocking {
            val box = outbox()
            box.enqueue(1, 7, "test", "a")
            answer = { throw java.io.IOException("offline") }
            assertEquals(1, box.drain(target()).waiting)
        }

    @Test fun `rows of another server or user are never sent with this login`() =
        runBlocking {
            val box = outbox()
            box.enqueue(1, 7, "test", "mine")
            box.enqueue(1, 8, "test", "other user")
            box.enqueue(2, 7, "test", "other server")
            box.drain(target(), ignoreBackoff = true)
            assertEquals(listOf("mine"), seen)
            assertEquals(2, db.outbox().countAll())
        }

    @Test fun `a kind this version does not know is kept and never loops`() =
        runBlocking {
            val box = outbox()
            box.enqueue(1, 7, "from-the-future", "x")
            box.enqueue(1, 7, "test", "a")
            val result = box.drain(target(), ignoreBackoff = true)
            assertEquals(listOf("a"), seen)
            assertEquals(1, result.waiting)
        }

    @Test fun `the table is bounded per kind, newest rows win`() =
        runBlocking {
            val box = outbox(maxPerKind = 3)
            repeat(6) { box.enqueue(1, 7, "test", "p$it") }
            box.drain(target())
            assertEquals(listOf("p3", "p4", "p5"), seen)
        }

    @Test fun `rows older than a month are forgotten`() =
        runBlocking {
            val box = outbox()
            box.enqueue(1, 7, "test", "old")
            now += Outbox.MAX_AGE_MS + 1
            box.enqueue(1, 7, "test", "new")
            box.drain(target())
            assertEquals(listOf("new"), seen)
        }

    @Test fun `a position is never forgotten for its age`() =
        runBlocking {
            val box = outbox()
            box.enqueue(1, 7, "progress_put", "page 80")
            now += Outbox.MAX_AGE_MS + 1
            box.drain(target())
            assertEquals(1, db.outbox().countAll())
        }

    @Test fun `clear forgets everything`() =
        runBlocking {
            val box = outbox()
            box.enqueue(1, 7, "test", "a")
            box.clear()
            assertEquals(0, db.outbox().countAll())
        }

    @Test fun `rows survive the app being closed`() =
        runBlocking {
            val file = folder.newFile("moreader-outbox.db").also { it.delete() }

            fun open() = Room.databaseBuilder(context, MoreaderDatabase::class.java, file.path).allowMainThreadQueries().build()

            val first = open()
            Outbox(first.outbox(), clock = { now }).enqueue(1, 7, "test", "kept")
            first.close()

            val second = open()
            val row = second.outbox().due(1, 7, Long.MAX_VALUE, 0, 10).single()
            assertEquals("kept", row.payloadJson)
            assertNotNull(row.createdAt)
            assertTrue(row.id > 0)
            second.close()
        }
}
