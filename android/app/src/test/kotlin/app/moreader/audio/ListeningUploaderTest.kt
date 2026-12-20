package app.moreader.audio

import app.moreader.support.FakeServer
import app.moreader.support.TestHttp
import kotlinx.coroutines.test.runTest
import mockwebserver3.MockResponse
import mockwebserver3.SocketEffect
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.concurrent.atomic.AtomicInteger

/** Listening time goes out through the real API client to a scripted server. */
class ListeningUploaderTest {
    private val fake = FakeServer()

    @After fun tearDown() = fake.stop()

    private fun uploader(): ListeningUploader {
        fake.start()
        val api = TestHttp(listOf(fake.baseUrl)).api(fake.baseUrl)
        return ListeningUploader(api.listeningSink())
    }

    private fun chunk(
        id: String,
        seconds: Int = 60,
    ) = ListeningChunk(seconds, 1_700_000_000, id)

    private val ok = """{"id":1,"item_id":9,"seconds":60,"started_at":1700000000}"""

    @Test fun `a chunk is posted with its seconds, start and client id`() =
        runTest {
            fake.json("POST", "/api/v1/items/9/listening", ok, 201)
            val up = uploader()
            up.enqueue(9, chunk("abc-123", 42))
            assertTrue(up.drain())
            val body = fake.requests
                .single()
                .body!!
                .utf8()
            assertTrue(body, """"seconds":42""" in body)
            assertTrue(body, """"client_id":"abc-123"""" in body)
            assertTrue(body, """"started_at":1700000000""" in body)
            assertEquals(0, up.pending)
        }

    @Test fun `a failed upload is retried with the same client id, so the server counts it once`() =
        runTest {
            val calls = AtomicInteger()
            fake.on("POST", "/api/v1/items/9/listening") {
                // the first attempt: the server stored nothing and went away; the second one works
                if (calls.incrementAndGet() == 1) {
                    MockResponse.Builder().onResponseStart(SocketEffect.CloseSocket()).build()
                } else {
                    FakeServer.jsonResponse(ok, 201)
                }
            }
            val up = uploader()
            up.enqueue(9, chunk("once-only"))
            assertFalse("the first attempt fails", up.drain())
            assertEquals("the chunk stays queued", 1, up.pending)
            assertTrue(up.drain())
            assertEquals(0, up.pending)

            val ids = fake.requests.map { Regex(""""client_id":"([^"]+)"""").find(it.body!!.utf8())!!.groupValues[1] }
            assertEquals(listOf("once-only", "once-only"), ids)
        }

    @Test fun `a server error keeps the chunk, a refusal drops it`() =
        runTest {
            fake.json("POST", "/api/v1/items/1/listening", """{"error":"boom","message":"boom"}""", 503)
            fake.json("POST", "/api/v1/items/2/listening", """{"error":"bad_request","message":"seconds"}""", 400)
            val up = uploader()
            up.enqueue(1, chunk("a"))
            assertFalse(up.drain())
            assertEquals(1, up.pending)

            val other = uploader2()
            other.enqueue(2, chunk("b"))
            assertTrue("a 400 can never succeed: dropped, queue drained", other.drain())
            assertEquals(0, other.pending)
        }

    private fun uploader2() = ListeningUploader(TestHttp(listOf(fake.baseUrl)).api(fake.baseUrl).listeningSink())

    @Test fun `a 429 or 408 is retried, other 4xx are not`() =
        runTest {
            fake.json("POST", "/api/v1/items/1/listening", """{"error":"slow","message":"slow"}""", 429)
            fake.json("POST", "/api/v1/items/2/listening", """{"error":"timeout","message":"slow"}""", 408)
            val up = uploader()
            up.enqueue(1, chunk("a"))
            up.enqueue(2, chunk("b"))
            assertFalse(up.drain())
            assertEquals(2, up.pending)
        }

    @Test fun `chunks go out in order and a failure stops the rest`() =
        runTest {
            val order = mutableListOf<String>()
            val up =
                ListeningUploader(
                    ListeningSink { _, c ->
                        order += c.clientId
                        if (c.clientId == "second") throw java.io.IOException("offline")
                    },
                )
            up.enqueue(1, chunk("first"))
            up.enqueue(1, chunk("second"))
            up.enqueue(1, chunk("third"))
            assertFalse(up.drain())
            assertEquals(listOf("first", "second"), order)
            assertEquals(2, up.pending)
        }

    @Test fun `the queue is bounded while the server stays away`() {
        val up = ListeningUploader(ListeningSink { _, _ -> }, maxQueued = 3)
        repeat(10) { up.enqueue(1, chunk("c$it")) }
        assertEquals(3, up.pending)
    }
}
