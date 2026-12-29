package app.moreader.sync

import app.moreader.data.api.ProgressInfoDto
import app.moreader.data.api.PutProgressRequestDto
import app.moreader.data.api.PutProgressResult
import app.moreader.data.outbox.OutboxTarget
import app.moreader.data.phone.PhoneIds
import app.moreader.data.sync.OutboxHandlers
import app.moreader.data.sync.PositionRule
import app.moreader.data.sync.ProgressStore
import app.moreader.data.sync.SyncWriter
import app.moreader.support.AccountFixture
import app.moreader.support.FakeServer
import app.moreader.support.PlainTestApplication
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** Positions of somebody who reads on: every one is on the phone, few are requests (ADR 0032). */
@Config(application = PlainTestApplication::class)
@RunWith(RobolectricTestRunner::class)
class KeptPositionsTest {
    @get:Rule val folder = TemporaryFolder()
    private val fake = FakeServer()
    private lateinit var a: AccountFixture
    private lateinit var progress: ProgressStore
    private var clock = 5_000_000L
    private val wakes = mutableListOf<Long>()

    @Volatile
    private var server = "null"

    @Before fun setUp() {
        fake.on("GET", PATH) { FakeServer.jsonResponse(server) }
        fake.on("PUT", PATH) { request ->
            server = """{"item_id":9,""" + request.body!!
                .utf8()
                .drop(1)
                .dropLast(1) + ""","changed_at":1,"device_id":8}"""
            FakeServer.jsonResponse(server)
        }
        fake.json("GET", "/api/v1/auth/devices", """[{"id":8,"name":"Phone","created_at":1,"last_seen":2,"current":true}]""")
        fake.start()
        a = AccountFixture(fake, folder.newFolder("files"))
        val writer = SyncWriter(a.outbox, a.serverId, a.userId, kickIn = { wakes += it })
        progress =
            ProgressStore(a.api, a.db.personal(), writer, PositionRule(a.api, a.db.journal(), a.serverId), clock = { clock })
    }

    @After fun tearDown() {
        a.close()
        fake.stop()
    }

    private fun page(number: Int) =
        PutProgressRequestDto(JsonObject(mapOf("page" to JsonPrimitive(number))), number.toDouble(), 1_000L + number)

    private fun sent() = fake.requests
        .filter {
            it.method == "PUT"
        }.map { Regex("\"page\":(\\d+)").find(it.body!!.utf8())!!.groupValues[1].toInt() }

    private suspend fun stored() = a.db
        .personal()
        .progress(1, 9)!!
        .percent
        .toInt()

    private suspend fun waiting() = a.db
        .outbox()
        .all(1, 7)
        .map { it.dedupeKey }

    @Test fun `an hour of a comic is one request a minute, and every page is on the phone at once`() =
        runBlocking {
            // A page every ten seconds.
            for (number in 1..360) {
                progress.keep(9, page(number))
                assertEquals(number, stored())
                clock += 10_000
            }
            assertEquals((1..360 step 6).toList(), sent())
            assertEquals(
                "one question and one position each time",
                60,
                fake.requests.count {
                    it.method == "GET" &&
                        it.url.encodedPath == PATH
                },
            )
            assertEquals("what was not sent waits in the outbox", listOf("progress:9"), waiting())
        }

    @Test fun `closing the reader sends the last page, once`() =
        runBlocking {
            progress.keep(9, page(1))
            progress.keep(9, page(2))
            assertEquals(listOf(1), sent())
            assertTrue(progress.unsent(9))

            assertTrue(progress.settle(9) is PutProgressResult.Saved)
            assertEquals(listOf(1, 2), sent())
            assertEquals(emptyList<String>(), waiting())
            assertNull("nothing is left to send", progress.settle(9))

            // Straight after a send the next one is held back again.
            progress.keep(9, page(3))
            assertEquals(listOf(1, 2), sent())
        }

    @Test fun `a reader who stays on a page is not waited for`() =
        runBlocking {
            progress.keep(9, page(1))
            assertEquals(emptyList<Long>(), wakes)
            clock += 20_000
            progress.keep(9, page(2))
            assertEquals("the sender looks at the outbox a little after the minute", listOf(70_000L), wakes)
        }

    @Test fun `what the outbox sent is not sent again`() =
        runBlocking {
            progress.keep(9, page(1))
            clock += 50_000
            progress.keep(9, page(2))
            val handlers =
                OutboxHandlers(
                    a.api,
                    a.db.personal(),
                    a.db.visibility(),
                    a.outbox,
                    1,
                    7,
                    journal = a.db.journal(),
                    onProgressSent = progress::onSent,
                )
            a.outbox.drain(OutboxTarget(1, 7, handlers.all()), ignoreBackoff = true)
            assertEquals(listOf(1, 2), sent())
            assertNull(progress.settle(9))
            clock += 20_000
            progress.keep(9, page(3))
            assertEquals("the minute counts from there", listOf(1, 2), sent())
        }

    @Test fun `another device's later place is still asked about when the reader closes`() =
        runBlocking {
            progress.keep(9, page(1))
            progress.keep(9, page(2))
            server = """{"item_id":9,"locator":{"page":80},"percent":80.0,"updated_at":2000,"changed_at":2000,"device_id":3}"""
            val answer = progress.settle(9) as PutProgressResult.Stale
            assertEquals(80.0, answer.current.percent, 0.0)
            assertEquals("ours waits for the answer", listOf("progress:9"), waiting())
            assertEquals(2, stored())
            assertEquals(listOf(1), sent())
        }

    @Test fun `without a server everything waits on the phone, and the next minute tries again`() =
        runBlocking {
            fake.stop()
            assertTrue(progress.keep(9, page(1)) is PutProgressResult.Saved)
            assertTrue(progress.keep(9, page(2)) is PutProgressResult.Saved)
            clock += 60_000
            assertTrue(progress.keep(9, page(3)) is PutProgressResult.Saved)
            assertEquals(3, stored())
            assertEquals(listOf("progress:9"), waiting())
        }

    @Test fun `a clock that is set back does not stop the sending`() =
        runBlocking {
            progress.keep(9, page(1))
            clock -= 3_600_000
            progress.keep(9, page(2))
            assertEquals(listOf(1, 2), sent())
        }

    @Test fun `a book of the phone is never sent`() =
        runBlocking {
            val item = PhoneIds.itemId(3)
            repeat(3) {
                assertTrue(progress.keep(item, page(it + 1)) is PutProgressResult.Saved)
                clock += 70_000
            }
            assertNull(progress.settle(item))
            assertEquals(3.0, (progress.local(item) as ProgressInfoDto).percent, 0.0)
            assertEquals(0, fake.requests.size)
            assertEquals(emptyList<String>(), waiting())
        }

    private companion object {
        const val PATH = "/api/v1/items/9/progress"
    }
}
