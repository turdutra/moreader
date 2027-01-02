package app.moreader.instep

import app.moreader.data.api.ProgressInfoDto
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.instep.InStepOffers
import app.moreader.data.instep.InStepStore
import app.moreader.support.Broken
import app.moreader.support.FakeServer
import app.moreader.support.TestHttp
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment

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
}
