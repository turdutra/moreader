package app.moreader.audio

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.outbox.Outbox
import app.moreader.data.outbox.OutboxTarget
import app.moreader.support.FakeServer
import app.moreader.support.TestHttp
import kotlinx.coroutines.runBlocking
import mockwebserver3.MockResponse
import mockwebserver3.SocketEffect
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import java.util.concurrent.atomic.AtomicInteger

/** Listening time goes out through the persistent outbox and the real API client to a scripted server. */
@RunWith(RobolectricTestRunner::class)
class ListeningOutboxTest {
    private val fake = FakeServer()
    private lateinit var db: MoreaderDatabase
    private lateinit var outbox: Outbox
    private lateinit var listening: ListeningOutbox
    private var now = 5_000_000L
    private var unauthorized = 0

    @Before fun setUp() {
        db = MoreaderDatabase.inMemory(ApplicationProvider.getApplicationContext<Context>())
        outbox = Outbox(db.outbox(), clock = { now })
        listening = ListeningOutbox(outbox)
    }

    @After fun tearDown() {
        db.close()
        fake.stop()
    }

    private fun target(): OutboxTarget {
        fake.start()
        val api = TestHttp(listOf(fake.baseUrl)).api(fake.baseUrl)
        return OutboxTarget(1, 7, mapOf(ListeningOutbox.KIND to ListeningOutbox.handler(api.listeningSink()) { unauthorized++ }))
    }

    private fun chunk(
        id: String,
        seconds: Int = 60,
    ) = ListeningChunk(seconds, 1_700_000_000, id)

    private val ok = """{"id":1,"item_id":9,"seconds":60,"started_at":1700000000}"""

    private fun clientIds() = fake.requests.map { Regex(""""client_id":"([^"]+)"""").find(it.body!!.utf8())!!.groupValues[1] }

    @Test fun `a chunk is posted with its seconds, start and client id`() =
        runBlocking {
            fake.json("POST", "/api/v1/items/9/listening", ok, 201)
            listening.enqueue(1, 7, 9, chunk("abc-123", 42))
            assertEquals(1, db.outbox().count(1))
            val result = outbox.drain(target())
            assertEquals(1, result.sent)
            val body = fake.requests
                .single()
                .body!!
                .utf8()
            assertTrue(body, """"seconds":42""" in body)
            assertTrue(body, """"client_id":"abc-123"""" in body)
            assertTrue(body, """"started_at":1700000000""" in body)
            assertEquals(0, db.outbox().count(1))
        }

    @Test fun `a failed upload is retried with the same client id, so the server counts it once`() =
        runBlocking {
            val calls = AtomicInteger()
            fake.on("POST", "/api/v1/items/9/listening") {
                // the first attempt: the server stored nothing and went away; the second one works
                if (calls.incrementAndGet() == 1) {
                    MockResponse.Builder().onResponseStart(SocketEffect.CloseSocket()).build()
                } else {
                    FakeServer.jsonResponse(ok, 201)
                }
            }
            listening.enqueue(1, 7, 9, chunk("once-only"))
            val t = target()
            assertEquals("the chunk stays in the outbox", 1, outbox.drain(t).waiting)
            assertEquals(0, outbox.drain(t, ignoreBackoff = true).waiting)
            assertEquals(listOf("once-only", "once-only"), clientIds())
        }

    @Test fun `chunks of different books wait together and each goes to its own book`() =
        runBlocking {
            // listened offline to book 1, then opened book 2: nothing may be lost when the player moves on
            fake.json("POST", "/api/v1/items/1/listening", ok, 201)
            fake.json("POST", "/api/v1/items/2/listening", ok, 201)
            listening.enqueue(1, 7, 1, chunk("a"))
            listening.enqueue(1, 7, 2, chunk("b"))
            outbox.drain(target())
            assertEquals(listOf("/api/v1/items/1/listening", "/api/v1/items/2/listening"), fake.requests.map { it.url.encodedPath })
        }

    @Test fun `a server error keeps the chunk, a refusal drops it`() =
        runBlocking {
            fake.json("POST", "/api/v1/items/1/listening", """{"error":"boom","message":"boom"}""", 503)
            fake.json("POST", "/api/v1/items/2/listening", """{"error":"bad_request","message":"seconds"}""", 400)
            listening.enqueue(1, 7, 2, chunk("never"))
            assertEquals("a 400 can never succeed: dropped", 0, outbox.drain(target()).waiting)

            listening.enqueue(1, 7, 1, chunk("a"))
            assertEquals(1, outbox.drain(target()).waiting)
        }

    @Test fun `a 429 or 408 is retried, other 4xx are not`() =
        runBlocking {
            fake.json("POST", "/api/v1/items/1/listening", """{"error":"slow","message":"slow"}""", 429)
            listening.enqueue(1, 7, 1, chunk("a"))
            assertEquals(1, outbox.drain(target()).waiting)

            fake.json("POST", "/api/v1/items/1/listening", """{"error":"timeout","message":"slow"}""", 408)
            assertEquals(1, outbox.drain(target(), ignoreBackoff = true).waiting)
        }

    @Test fun `a refused token ends the session through the handler and keeps the chunk`() =
        runBlocking {
            fake.json("POST", "/api/v1/items/1/listening", """{"error":"unauthorized","message":"no"}""", 401)
            listening.enqueue(1, 7, 1, chunk("a"))
            assertEquals(1, outbox.drain(target()).waiting)
            assertEquals(1, unauthorized)
        }

    @Test fun `a row the handler cannot read is dropped, not retried for ever`() =
        runBlocking {
            outbox.enqueue(1, 7, ListeningOutbox.KIND, "{not json")
            assertEquals(0, outbox.drain(target()).waiting)
        }
}
