package app.moreader.api

import app.moreader.data.api.CreateBookmarkRequestDto
import app.moreader.data.api.CreateCollectionRequestDto
import app.moreader.data.api.CreateReadRequestDto
import app.moreader.data.api.ReviewRequestDto
import app.moreader.data.model.ReadStatus
import app.moreader.support.FakeServer
import app.moreader.support.TestHttp
import kotlinx.coroutines.test.runTest
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** Every call the offline layer makes, with the exact method, path, query and body the server expects. */
class SyncApiTest {
    private val fake = FakeServer()

    @After fun tearDown() = fake.stop()

    private val collection =
        """{"id":4,"name":"N","kind":"folder","ordered":false,"visibility":"private","position":0,"owner":"a","mine":true,"created_at":1,"updated_at":2}"""

    private fun api(): app.moreader.data.api.MoreaderApi {
        fake.start()
        return TestHttp(listOf(fake.baseUrl)).api(fake.baseUrl)
    }

    private fun last() = fake.requests.last().let {
        Triple(it.method, it.url.encodedPath + (it.url.encodedQuery?.let { q -> "?$q" } ?: ""), it.body?.utf8().orEmpty())
    }

    @Test fun `the feeds are asked from the cursor`() =
        runTest {
            fake.json(
                "GET",
                "/api/v1/me/changes",
                """{"server_time":9,"reviews":[],"reads":[],"collections":[],"collection_works":[],"hidden_works":[],"annotations":[]}""",
            )
            fake.json("GET", "/api/v1/progress", """{"server_time":9,"progress":[]}""")
            val api = api()
            assertEquals(9L, api.changes(123).serverTime)
            assertEquals(Triple("GET", "/api/v1/me/changes?since=123", ""), last())
            api.progressSince(0)
            assertEquals(Triple("GET", "/api/v1/progress?since=0", ""), last())
        }

    @Test fun `reviews and reads`() =
        runTest {
            fake.json(
                "PUT",
                "/api/v1/works/3/review",
                """{"work_id":3,"body":"b","private":true,"created_at":1,"updated_at":2,"rating_half_stars":7}""",
            )
            fake.json("DELETE", "/api/v1/works/3/review", "", 204)
            fake.json("POST", "/api/v1/works/3/reads", """{"id":5,"work_id":3,"status":"finished","created_at":1,"updated_at":2}""", 201)
            fake.json("PATCH", "/api/v1/reads/5", """{"id":5,"work_id":3,"status":"reading","created_at":1,"updated_at":2}""")
            fake.json("DELETE", "/api/v1/reads/5", "", 204)
            val api = api()

            assertEquals(7L, api.putReview(3, ReviewRequestDto("b", true, 7)).ratingHalfStars)
            assertEquals(Triple("PUT", "/api/v1/works/3/review", """{"body":"b","private":true,"rating_half_stars":7}"""), last())
            api.deleteReview(3)
            assertEquals("DELETE", last().first)
            assertEquals(5L, api.createRead(3, CreateReadRequestDto(ReadStatus.Finished, finishedOn = "2026-12-01")).id)
            assertEquals(Triple("POST", "/api/v1/works/3/reads", """{"status":"finished","finished_on":"2026-12-01"}"""), last())
            api.updateRead(5, JsonObject(mapOf("status" to JsonPrimitive("reading"), "finished_on" to JsonNull)))
            assertEquals(Triple("PATCH", "/api/v1/reads/5", """{"status":"reading","finished_on":null}"""), last())
            api.deleteRead(5)
            assertEquals(Triple("DELETE", "/api/v1/reads/5", ""), last())
        }

    @Test fun `folders`() =
        runTest {
            fake.json("POST", "/api/v1/collections", collection, 201)
            fake.json("PATCH", "/api/v1/collections/4", collection)
            fake.json("DELETE", "/api/v1/collections/4", "", 204)
            fake.json("POST", "/api/v1/collections/4/move", collection)
            fake.json("PUT", "/api/v1/collections/4/order", "", 204)
            fake.json("POST", "/api/v1/collections/4/works", """{"added":2}""")
            fake.json("DELETE", "/api/v1/collections/4/works/9", "", 204)
            fake.json("GET", "/api/v1/collections/4/works", """{"total":0,"limit":200,"offset":0,"items":[]}""")
            val api = api()

            api.createCollection(CreateCollectionRequestDto("N", parentId = 2, kind = "folder", ordered = true))
            assertEquals(Triple("POST", "/api/v1/collections", """{"name":"N","kind":"folder","ordered":true,"parent_id":2}"""), last())
            api.updateCollection(4, JsonObject(mapOf("name" to JsonPrimitive("M"), "description" to JsonNull)))
            assertEquals(Triple("PATCH", "/api/v1/collections/4", """{"name":"M","description":null}"""), last())
            api.moveCollection(4, null)
            assertEquals(Triple("POST", "/api/v1/collections/4/move", """{"parent_id":null}"""), last())
            api.moveCollection(4, 2)
            assertEquals("""{"parent_id":2}""", last().third)
            api.setCollectionOrder(4, listOf(3, 1))
            assertEquals(Triple("PUT", "/api/v1/collections/4/order", """{"work_ids":[3,1]}"""), last())
            assertEquals(2L, api.addCollectionWorks(4, listOf(1, 2)).added)
            assertEquals(Triple("POST", "/api/v1/collections/4/works", """{"work_ids":[1,2]}"""), last())
            api.removeCollectionWork(4, 9)
            assertEquals(Triple("DELETE", "/api/v1/collections/4/works/9", ""), last())
            api.collectionWorks(4, 200, 0)
            assertEquals("GET", last().first)
            assertTrue(last().second.endsWith("limit=200&offset=0&include_hidden=true"))
            api.deleteCollection(4)
            assertEquals(Triple("DELETE", "/api/v1/collections/4", ""), last())
        }

    @Test fun `hiding, bookmarks, and the include_hidden switch of the lists`() =
        runTest {
            fake.json("POST", "/api/v1/me/hidden", """{"hidden":1}""")
            fake.json("DELETE", "/api/v1/me/hidden/7", "", 204)
            fake.json(
                "POST",
                "/api/v1/items/30/bookmarks",
                """{"id":"u1","item_id":30,"kind":"bookmark","locator":{"type":"comic","page":4,"pages":9},"created_at":1,"updated_at":2,"page":4}""",
                201,
            )
            fake.json(
                "PATCH",
                "/api/v1/bookmarks/u1",
                """{"id":"u1","item_id":30,"kind":"bookmark","locator":{},"created_at":1,"updated_at":3,"note":"n"}""",
            )
            fake.json("DELETE", "/api/v1/bookmarks/u1", "", 204)
            fake.json("GET", "/api/v1/works", """{"total":0,"limit":50,"offset":0,"items":[]}""")
            fake.json("GET", "/api/v1/continue", "[]")
            val api = api()

            assertEquals(1L, api.hideWorks(listOf(7)).hidden)
            assertEquals(Triple("POST", "/api/v1/me/hidden", """{"work_ids":[7]}"""), last())
            api.unhideWork(7)
            assertEquals(Triple("DELETE", "/api/v1/me/hidden/7", ""), last())
            val locator = JsonObject(mapOf("type" to JsonPrimitive("comic"), "page" to JsonPrimitive(4), "pages" to JsonPrimitive(9)))
            assertEquals("u1", api.createBookmark(30, CreateBookmarkRequestDto(id = "u1", locator = locator, note = "n")).id)
            assertEquals(
                Triple("POST", "/api/v1/items/30/bookmarks", """{"id":"u1","locator":{"type":"comic","page":4,"pages":9},"note":"n"}"""),
                last(),
            )
            api.updateBookmark("u1", JsonObject(mapOf("note" to JsonNull)))
            assertEquals(Triple("PATCH", "/api/v1/bookmarks/u1", """{"note":null}"""), last())
            api.deleteBookmark("u1")
            assertEquals("/api/v1/bookmarks/u1", last().second)

            api.listWorks(50, 0, null, null)
            assertEquals("/api/v1/works?limit=50&offset=0", last().second)
            api.listWorks(50, 0, null, null, includeHidden = true)
            assertEquals("/api/v1/works?limit=50&offset=0&include_hidden=true", last().second)
            api.continueReading(12, includeHidden = true)
            assertEquals("/api/v1/continue?limit=12&include_hidden=true", last().second)
        }

    @Test fun `an error status of a no-content call is an exception with its status`() =
        runTest {
            fake.json("DELETE", "/api/v1/reads/5", """{"error":"not_found","message":"No such read of yours"}""", 404)
            val api = api()
            val error = app.moreader.support.expectThrows<app.moreader.data.api.ApiException> { api.deleteRead(5) }
            assertEquals(404, error.status)
            assertEquals("not_found", error.code)
        }
}
