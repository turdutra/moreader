package app.moreader.instep

import app.moreader.data.api.ProgressInfoDto
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.instep.InStepOffers
import app.moreader.data.instep.InStepStore
import app.moreader.support.Broken
import app.moreader.support.FakeServer
import app.moreader.support.TestHttp
import app.moreader.support.fillUp
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import mockwebserver3.MockResponse
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

/** The map is kept, so that the offer works without the server; a "no" is remembered. */
@RunWith(RobolectricTestRunner::class)
class InStepOffersTest {
    private val server = FakeServer()
    private lateinit var db: MoreaderDatabase
    private var listened = 930.0

    @Before fun setUp() {
        server.start()
        db = MoreaderDatabase.inMemory(RuntimeEnvironment.getApplication())
        server.json(
            "GET",
            "/api/v1/items/1",
            """{"id":1,"work_id":7,"work_title":"B","authors":[],"library_id":1,"kind":"epub",
               "files_count":1,"missing":false}""",
        )
        server.json(
            "GET",
            "/api/v1/works/7/in-step",
            """{"level":1,"ebook_item_id":1,"audio_item_id":2,"chapters":["a.xhtml"],"made_at":0,
               "anchors":[[0,0,0],[3000,0,1]],"titles":[{"seconds":0,"title":"One"}]}""",
        )
    }

    @After fun tearDown() {
        db.close()
        server.server.close()
    }

    private fun offers() =
        InStepOffers(InStepStore(TestHttp(listOf(server.baseUrl)).api(server.baseUrl), db.journal(), serverId = 1)) { item ->
            if (item == 2L) {
                ProgressInfoDto(
                    itemId = 2,
                    locator = buildJsonObject { put("position_s", JsonPrimitive(listened)) },
                    percent = 30.0,
                    positionS = listened,
                    updatedAt = 10,
                    changedAt = 10,
                )
            } else {
                null
            }
        }

    @Test fun `offered without the server from the kept map, and not again once declined`() =
        runBlocking {
            assertEquals("One", offers().forReading(1, null)?.title)
            server.broken = Broken.BadGateway
            val offline = offers().forReading(1, null)
            assertNotNull(offline)
            offers().decline(1, offline!!.seconds)
            assertNull(offers().forReading(1, null))
            // Chosen on the book's page: asked for again.
            val asked = offers()
            asked.ask(1)
            assertEquals(true, asked.forReading(1, null)?.asked)
            // The other place moved on.
            listened = 2000.0
            assertNotNull(offers().forReading(1, null))
        }

    @Test fun `a book without a map is no failure, and a map that is gone is forgotten`() =
        runBlocking {
            assertNotNull(offers().forReading(1, null))
            server.json("GET", "/api/v1/works/7/in-step", "", 204)
            assertNull(offers().forReading(1, null))
            // Without the server nothing of the old one is left.
            server.broken = Broken.BadGateway
            assertNull(offers().forReading(1, null))
        }

    private fun asked(path: String) = server.requests.count { it.url.encodedPath == path }

    private val map = """{"level":1,"ebook_item_id":1,"audio_item_id":2,"chapters":["a.xhtml"],"made_at":0,
               "anchors":[[0,0,0],[3000,0,1]],"titles":[{"seconds":0,"title":"One"}]}"""

    private fun store(knownWork: Long? = 7) =
        InStepStore(TestHttp(listOf(server.baseUrl)).api(server.baseUrl), db.journal(), serverId = 1, knownWork = { knownWork })

    @Test fun `those who ask at the same moment ask once, and a book this phone knows is not asked for`() =
        runBlocking {
            val store = store()
            val maps = List(3) { async(start = CoroutineStart.UNDISPATCHED) { store.refresh(1) } }.awaitAll()
            assertEquals(listOf(2L, 2L, 2L), maps.map { it?.audioItemId })
            assertEquals(1, asked("/api/v1/works/7/in-step"))
            assertEquals(0, asked("/api/v1/items/1"))
            // Later it may be another one.
            store.refresh(1)
            assertEquals(2, asked("/api/v1/works/7/in-step"))
        }

    @Test fun `a map that is the same is neither sent nor written again`() =
        runBlocking {
            var sent = 0
            server.on("GET", "/api/v1/works/7/in-step") { request ->
                if (request.headers["If-None-Match"] == "\"m1\"") {
                    MockResponse.Builder().code(304).build()
                } else {
                    sent++
                    FakeServer.jsonResponse(map, 200, "ETag" to "\"m1\"")
                }
            }
            store().refresh(1)
            val kept = db.journal().cache(1, "instep:1")
            assertEquals(2, store().refresh(1)?.anchors?.size)
            assertEquals("the audiobook has the same one", 2L, store().refresh(2)?.audioItemId)
            assertEquals(1, sent)
            assertEquals(kept, db.journal().cache(1, "instep:1"))
        }

    @Test fun `an item that is in another book by now is asked about there`() =
        runBlocking {
            assertEquals(2L, store(knownWork = 99).refresh(1)?.audioItemId)
            assertEquals(1, asked("/api/v1/items/1"))
        }

    @Test fun `the places of both are asked for together`() =
        runBlocking {
            val both = CountDownLatch(2)
            val offers =
                InStepOffers(store()) {
                    both.countDown()
                    withContext(Dispatchers.IO) { assertTrue("one waited for the other", both.await(5, TimeUnit.SECONDS)) }
                    null
                }
            assertNull(offers.forReading(1, null))
        }

    @Test fun `a map longer than a row Android gives back is used and not kept`() =
        runBlocking {
            val anchors = (0..120_000).joinToString(",") { "[$it.25,0,0.123456]" }
            server.json(
                "GET",
                "/api/v1/works/7/in-step",
                """{"level":2,"ebook_item_id":1,"audio_item_id":2,"chapters":["a.xhtml"],"made_at":0,
                   "anchors":[$anchors],"titles":[]}""",
            )
            val store = InStepStore(TestHttp(listOf(server.baseUrl)).api(server.baseUrl), db.journal(), serverId = 1)
            assertEquals(120_001, store.refresh(1)!!.anchors.size)
            // The second opening reads what is kept: a row of over 2 MB throws.
            assertEquals(120_001, store.refresh(1)!!.anchors.size)
            assertNull(store.kept(1))
        }

    @Test fun `a phone without room has the map all the same`() =
        runBlocking {
            val anchors = (0..9_000).joinToString(",") { "[$it.25,0,0.123456]" }
            server.json(
                "GET",
                "/api/v1/works/7/in-step",
                """{"level":2,"ebook_item_id":1,"audio_item_id":2,"chapters":["a.xhtml"],"made_at":0,
                   "anchors":[$anchors],"titles":[]}""",
            )
            val store = InStepStore(TestHttp(listOf(server.baseUrl)).api(server.baseUrl), db.journal(), serverId = 1)
            db.fillUp()
            assertEquals(9_001, store.refresh(1)!!.anchors.size)
            assertNull(store.kept(1))
        }
}
