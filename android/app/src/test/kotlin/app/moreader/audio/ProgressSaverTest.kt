package app.moreader.audio

import app.moreader.data.api.ApiException
import app.moreader.data.api.PutProgressRequestDto
import app.moreader.data.api.PutProgressResult
import app.moreader.support.FakeServer
import app.moreader.support.TestHttp
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.currentTime
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import kotlinx.serialization.json.JsonObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.concurrent.ConcurrentLinkedQueue

@OptIn(ExperimentalCoroutinesApi::class)
class ProgressSaverTest {
    private val fake = FakeServer()

    @After fun tearDown() = fake.stop()

    private fun body(position: Double) = ProgressBodies.audio(7, position, position, 3600.0, finished = false, nowS = 1_700_000_000)

    private fun saver(
        scope: TestScope,
        onStale: (app.moreader.data.api.ProgressInfoDto) -> Unit = {},
        sink: ProgressSink,
    ) = ProgressSaver(scope.backgroundScope, sink, intervalMs = 15_000, retryMs = 15_000, clock = { scope.currentTime }, onStale = onStale)

    private fun saved() =
        PutProgressResult.Saved(
            app.moreader.data.api
                .ProgressInfoDto(1, JsonObject(emptyMap()), 1.0, 1, 1),
        )

    @Test fun `the first position goes out at once, then at most one every 15 seconds with the latest position`() =
        runTest {
            val sent = mutableListOf<Pair<Long, Double?>>()
            val saver =
                saver(this) { b ->
                    sent += currentTime to b.positionS
                    saved()
                }

            saver.offer(body(1.0))
            runCurrent()
            assertEquals(listOf(0L to 1.0), sent)

            // positions arrive twice a second for 40 seconds
            for (i in 1..80) {
                advanceTimeBy(500)
                saver.offer(body(1.0 + i * 0.5))
            }
            runCurrent()
            // at 15 s and 30 s only, each time with the newest position at that moment
            assertEquals(listOf(0L, 15_000L, 30_000L), sent.map { it.first })
            assertEquals(listOf(1.0, 16.0, 31.0), sent.map { it.second })
        }

    @Test fun `the last position is never lost between the thread that offers and the one that sends`() {
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
        try {
            repeat(300) { round ->
                val sent = ConcurrentLinkedQueue<Double>()
                val saver =
                    ProgressSaver(scope, { b ->
                        sent += b.positionS!!
                        saved()
                    }, intervalMs = 0)
                for (i in 1..40) saver.offer(body(i.toDouble()))
                // Without a flush: what was offered last goes by itself.
                val end = System.nanoTime() + 5_000_000_000
                while (sent.lastOrNull() != 40.0 && System.nanoTime() < end) Thread.sleep(1)
                assertEquals("round $round", 40.0, sent.last(), 0.0)
            }
        } finally {
            scope.cancel()
        }
    }

    @Test fun `flush sends the waiting position now and ignores the interval (pause, stop)`() =
        runTest {
            val sent = mutableListOf<Double?>()
            val saver =
                saver(this) { b ->
                    sent += b.positionS
                    saved()
                }
            saver.offer(body(10.0))
            runCurrent()
            saver.offer(body(20.0)) // within the interval: waits
            runCurrent()
            assertEquals(listOf<Double?>(10.0), sent)
            saver.flush()
            assertEquals(listOf<Double?>(10.0, 20.0), sent)
            saver.flush() // nothing waiting
            assertEquals(2, sent.size)
        }

    @Test fun `a network error keeps the position and it is tried again later`() =
        runTest {
            val attempts = mutableListOf<Pair<Long, Double?>>()
            val saver =
                saver(this) { b ->
                    attempts += currentTime to b.positionS
                    if (attempts.size == 1) throw java.io.IOException("offline")
                    saved()
                }
            saver.offer(body(5.0))
            runCurrent()
            assertEquals(1, attempts.size)
            advanceTimeBy(15_001)
            runCurrent()
            assertEquals("tried again after the retry delay, with the same position", listOf(0L to 5.0, 15_000L to 5.0), attempts)
            advanceTimeBy(120_000)
            runCurrent()
            assertEquals("and not again once it was stored", 2, attempts.size)
        }

    @Test fun `a refusal that cannot succeed is dropped, not retried forever`() =
        runTest {
            var calls = 0
            val saver =
                saver(this) { _ ->
                    calls++
                    throw ApiException(400, "bad_request", "no")
                }
            saver.offer(body(1.0))
            runCurrent()
            advanceTimeBy(120_000)
            runCurrent()
            assertEquals(1, calls)
        }

    @Test fun `409 from the real server is reported with the server's position and not sent again`() =
        runTest {
            val conflict =
                """{"error":"stale_progress","message":"newer","current":{"item_id":9,"locator":{"file_id":2,"position_s":2000.0},""" +
                    """"percent":55.5,"updated_at":1700000500,"changed_at":1700000501,"position_s":2000.0}}"""
            fake.json("PUT", "/api/v1/items/9/progress", conflict, 409)
            fake.start()
            val api = TestHttp(listOf(fake.baseUrl)).api(fake.baseUrl)
            var stale: Double? = null
            val saver = saver(this, onStale = { stale = it.positionS }) { b -> api.putProgress(9, b) }

            saver.offer(body(100.0))
            runCurrent()
            // the call goes over a real socket: give it time
            val end = System.currentTimeMillis() + 5_000
            while (stale == null && System.currentTimeMillis() < end) {
                runCurrent()
                Thread.sleep(20)
            }
            assertEquals(2000.0, stale!!, 0.0)

            advanceTimeBy(60_000)
            runCurrent()
            assertEquals("the stale position is not retried", 1, fake.requests.size)
        }

    @Test fun `the progress body for audio carries the whole-book position, the file and the percent`() {
        val b = ProgressBodies.audio(fileId = 4, positionS = 900.0, offsetS = 150.0, totalS = 3600.0, finished = false, nowS = 55)
        assertEquals(900.0, b.positionS!!, 0.0)
        assertEquals(25.0, b.percent, 0.0)
        assertEquals(55L, b.updatedAt)
        assertEquals("""{"file_id":4,"position_s":900.0,"offset_s":150.0,"total_s":3600.0}""", b.locator.toString())
    }

    @Test fun `a finished audiobook is saved as 100 percent at the end`() {
        val b = ProgressBodies.audio(4, 3000.0, 10.0, 3600.0, finished = true, nowS = 1)
        assertEquals(100.0, b.percent, 0.0)
        assertEquals(3600.0, b.positionS!!, 0.0)
    }

    @Test fun `the comic body is the page, the page count and percent = page over pages`() {
        val b = ProgressBodies.comic(page = 12, pages = 48, nowS = 9)
        assertEquals("""{"type":"comic","page":12,"pages":48}""", b.locator.toString())
        assertEquals(25.0, b.percent, 0.0)
        assertTrue(b.positionS == null)
        assertEquals(100.0, ProgressBodies.comic(48, 48, 9).percent, 0.0)
    }
}
