package app.moreader.reading

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.outbox.Outbox
import app.moreader.data.outbox.OutboxGroup
import app.moreader.data.outbox.OutboxTarget
import app.moreader.data.reading.ReadingChunk
import app.moreader.data.reading.ReadingOutbox
import app.moreader.support.FakeServer
import app.moreader.support.TestHttp
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/** Reading time goes out through the persistent outbox and the real API client to a scripted server. */
@RunWith(RobolectricTestRunner::class)
class ReadingOutboxTest {
    private val fake = FakeServer()
    private lateinit var db: MoreaderDatabase
    private lateinit var outbox: Outbox

    @Before fun setUp() {
        db = MoreaderDatabase.inMemory(ApplicationProvider.getApplicationContext<Context>())
        outbox = Outbox(db.outbox(), clock = { 5_000_000L })
    }

    @After fun tearDown() {
        db.close()
        fake.stop()
    }

    private fun target(): OutboxTarget {
        fake.start()
        val api = TestHttp(listOf(fake.baseUrl)).api(fake.baseUrl)
        return OutboxTarget(1, 7, mapOf(ReadingOutbox.KIND to ReadingOutbox.handler(api)))
    }

    @Test fun `a chunk is posted with its words, and an older server's 404 drops it`() =
        runBlocking {
            val ok = """{"id":1,"item_id":9,"seconds":42,"started_at":1700000000,"words":310}"""
            fake.json("POST", "/api/v1/items/9/reading", ok, 201)
            fake.json("POST", "/api/v1/items/8/reading", """{"error":"not_found","message":"no"}""", 404)
            val reading = ReadingOutbox(outbox)
            reading.enqueue(1, 7, 9, ReadingChunk(1_700_000_000, 42, 310, "abc"))
            reading.enqueue(1, 7, 8, ReadingChunk(1_700_000_000, 42, null, "def"))
            val result = outbox.drain(target())
            assertEquals(1, result.sent)
            assertEquals(0, result.waiting)
            val body = fake.requests
                .first()
                .body!!
                .utf8()
            for (part in listOf(""""seconds":42""", """"words":310""", """"client_id":"abc"""", """"started_at":1700000000""")) {
                assertTrue(body, part in body)
            }
            // It is told of and held back like listening time.
            assertEquals(OutboxGroup.Listening, OutboxGroup.of(ReadingOutbox.KIND))
        }
}
