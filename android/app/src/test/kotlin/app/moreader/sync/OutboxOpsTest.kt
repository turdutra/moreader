package app.moreader.sync

import app.moreader.data.api.ApiJson
import app.moreader.data.model.ReadStatus
import app.moreader.data.outbox.IdRemap
import app.moreader.data.outbox.Outbox
import app.moreader.data.outbox.OutboxGroup
import app.moreader.data.sync.OutboxKinds
import app.moreader.data.sync.ProgressPutOp
import app.moreader.support.AccountFixture
import app.moreader.support.FakeServer
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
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
import java.util.concurrent.atomic.AtomicInteger

/**
 * The outbox with the real handlers against a scripted server (ADR 0015): order, temporary ids replaced by the ones
 * the server gives, retries that hold later rows back, refusals that undo the optimistic change.
 */
@RunWith(RobolectricTestRunner::class)
class OutboxOpsTest {
    @get:Rule val folder = TemporaryFolder()
    private val fake = FakeServer()
    private lateinit var a: AccountFixture

    @Before fun setUp() {
        fake.start()
        a = AccountFixture(fake, folder.newFolder("files"))
    }

    @After fun tearDown() {
        a.close()
        fake.stop()
    }

    private fun collectionJson(
        id: Long,
        name: String,
        parent: Long? = null,
    ) = """{"id":$id,"name":"$name","kind":"folder","ordered":false,"visibility":"private","position":0,"owner":"arthur","mine":true,""" +
        """"created_at":5,"updated_at":6${if (parent != null) ""","parent_id":$parent""" else ""}}"""

    private fun requestsOf(method: String) = fake.requests.filter { it.method == method }.map { it.url.encodedPath + " " + it.body?.utf8() }

    @Test fun `folders made offline are created in order, the temporary ids become the server's in the rows that follow`() =
        runBlocking {
            val parent = a.folders.create("Fantasy", null)
            val child = a.folders.create("Epic", parent, ordered = true)
            a.folders.addWorks(child, listOf(11, 12))
            assertTrue("temporary ids are negative", parent < 0 && child < 0 && parent != child)
            assertEquals(3, a.db.outbox().countAll())

            val next = AtomicInteger(100)
            fake.on("POST", "/api/v1/collections") { r ->
                val id = next.getAndIncrement().toLong()
                val name = Regex("\"name\":\"([^\"]+)\"").find(r.body!!.utf8())!!.groupValues[1]
                val parentId = Regex("\"parent_id\":(\\d+)")
                    .find(r.body!!.utf8())
                    ?.groupValues
                    ?.get(1)
                    ?.toLong()
                FakeServer.jsonResponse(collectionJson(id, name, parentId), 201)
            }
            fake.json("POST", "/api/v1/collections/101/works", """{"added":2}""")

            val result = a.drain()

            assertEquals(3, result.sent)
            assertEquals(0, a.db.outbox().countAll())
            val posts = requestsOf("POST")
            assertTrue(posts[0].startsWith("/api/v1/collections {"))
            assertTrue("the child names the parent's real id: ${posts[1]}", posts[1].contains("\"parent_id\":100"))
            assertEquals("/api/v1/collections/101/works {\"work_ids\":[11,12]}", posts[2])
            // the local rows moved to the real ids too
            val personal = a.db.personal()
            assertNull(personal.collection(1, parent))
            assertEquals(100L, personal.collection(1, 100)!!.id)
            assertEquals(100L, personal.collection(1, 101)!!.parentId)
            assertEquals(listOf(11L, 12L), personal.collectionWorks(1, 101).map { it.workId })
        }

    @Test fun `a later row naming a folder whose creation was refused is dropped, not sent to a made-up id`() =
        runBlocking {
            val id = a.folders.create("Doomed", null)
            a.folders.addWorks(id, listOf(5))
            fake.json("POST", "/api/v1/collections", """{"error":"invalid_request","message":"no"}""", 400)

            val result = a.drain()

            assertEquals(2, result.dropped)
            assertEquals(0, a.db.outbox().countAll())
            assertEquals("only the create was sent", 1, fake.requests.size)
            assertTrue(
                "the optimistic folder is taken back",
                a.db
                    .personal()
                    .collection(1, id)!!
                    .deleted,
            )
        }

    @Test fun `a row that waits in its backoff holds back the ordered rows after it, and the network error ends the round`() =
        runBlocking {
            a.folders.create("One", null)
            a.hidden.hide(9)
            fake.json("POST", "/api/v1/collections", """{"error":"busy","message":"later"}""", 503)

            val first = a.drain(ignoreBackoff = false)
            assertEquals(0, first.sent)
            assertEquals("the hide was not tried behind the folder", 1, fake.requests.size)
            assertEquals(2, a.db.outbox().countAll())

            // still in the backoff: nothing is sent, and the later row stays behind the waiting one
            val second = a.drain(ignoreBackoff = false)
            assertEquals(0, second.sent)
            assertEquals(1, fake.requests.size)

            a.now += Outbox.backoffMs(1)
            fake.json("POST", "/api/v1/collections", collectionJson(50, "One"), 201)
            fake.json("POST", "/api/v1/me/hidden", """{"hidden":1}""")
            assertEquals(2, a.drain(ignoreBackoff = false).sent)
        }

    @Test fun `a review the server fails on does not keep the folder and the hidden book away from it`() =
        runBlocking {
            a.shelf.saveReview(3, 8, "breaks the server")
            a.folders.create("One", null)
            a.hidden.hide(9)
            fake.json("PUT", "/api/v1/works/3/review", """{"error":"internal","message":"x"}""", 500)
            fake.json("POST", "/api/v1/collections", collectionJson(50, "One"), 201)
            fake.json("POST", "/api/v1/me/hidden", """{"hidden":1}""")

            val result = a.drain(ignoreBackoff = false)

            assertEquals(2, result.sent)
            assertEquals(
                listOf(OutboxKinds.REVIEW_PUT),
                a.db
                    .outbox()
                    .all(1, 7)
                    .map { it.kind },
            )
            assertEquals(a.now + Outbox.backoffMs(1), result.nextAttemptAt)
        }

    @Test fun `every kind that is sent has a group, so what holds it back was decided`() {
        for (kind in a.handlers().keys + "listening") assertTrue(kind, OutboxGroup.of(kind) != OutboxGroup.Other)
    }

    @Test fun `a progress 409 from another device keeps the row waiting and our position`() =
        runBlocking {
            val locator = JsonObject(mapOf("href" to JsonPrimitive("ch1")))
            // the server is down: the position is queued
            fake.json("PUT", "/api/v1/items/5/progress", """{"error":"offline","message":"x"}""", 503)
            val put = app.moreader.data.api
                .PutProgressRequestDto(locator, 10.0, 100)
            a.progress.put(5, put)
            assertEquals(1, a.db.outbox().countAll())
            assertEquals(
                10.0,
                a.db
                    .personal()
                    .progress(1, 5)!!
                    .percent,
                0.0,
            )

            val current = """{"item_id":5,"locator":{"href":"ch9"},"percent":80.0,"updated_at":500,"changed_at":501,"device_id":3}"""
            fake.on("PUT", "/api/v1/items/5/progress") {
                FakeServer.jsonResponse("""{"error":"stale_progress","message":"newer","current":$current}""", 409)
            }
            val result = a.drain()

            assertEquals(0, result.sent)
            assertEquals("held for the question", 1, result.waiting)
            assertEquals(
                10.0,
                a.db
                    .personal()
                    .progress(1, 5)!!
                    .percent,
                0.0,
            )
        }

    @Test fun `a position that is overtaken by a later one of this device while it is sent is dropped, not sent again`() =
        runBlocking {
            fake.json("PUT", "/api/v1/items/5/progress", """{"error":"offline","message":"x"}""", 503)
            val locator = JsonObject(mapOf("href" to JsonPrimitive("ch1")))
            a.progress.put(
                5,
                app.moreader.data.api
                    .PutProgressRequestDto(locator, 10.0, 100),
            )
            val own = """{"item_id":5,"locator":{"href":"ch9"},"percent":80.0,"updated_at":500,"changed_at":501,"device_id":8}"""
            fake.json("GET", "/api/v1/items/5/progress", own)
            fake.json("GET", "/api/v1/auth/devices", """[{"id":8,"name":"Phone","created_at":1,"last_seen":2,"current":true}]""")
            var puts = 0
            fake.on("PUT", "/api/v1/items/5/progress") {
                puts++
                // The reader on screen has sent a later one meanwhile, and with it this one stopped waiting.
                runBlocking { a.db.outbox().deleteAll() }
                FakeServer.jsonResponse("""{"error":"stale_progress","message":"newer","current":$own}""", 409)
            }

            a.drain()

            assertEquals(1, puts)
            assertEquals(0, a.db.outbox().countAll())
            assertEquals(
                80.0,
                a.db
                    .personal()
                    .progress(1, 5)!!
                    .percent,
                0.0,
            )
        }

    @Test fun `a position is queued before any request, so a kill in the middle loses nothing`() =
        runBlocking {
            fake.broken = app.moreader.support.Broken.NeverAnswers
            val sending =
                launch(kotlinx.coroutines.Dispatchers.Default) {
                    a.progress.put(
                        5,
                        app.moreader.data.api
                            .PutProgressRequestDto(JsonObject(emptyMap()), 10.0, 100),
                    )
                }
            withTimeout(5_000) { while (fake.requests.isEmpty()) delay(10) }
            sending.cancelAndJoin() // the process dies with the request on the way

            assertEquals(
                listOf("progress:5"),
                a.db
                    .outbox()
                    .all(1, 7)
                    .map { it.dedupeKey },
            )
            fake.broken = null
        }

    @Test fun `only the latest position of an item waits in the outbox`() =
        runBlocking {
            fake.json("PUT", "/api/v1/items/5/progress", """{"error":"offline","message":"x"}""", 503)
            for (p in listOf(10.0, 20.0, 30.0)) {
                a.progress.put(
                    5,
                    app.moreader.data.api
                        .PutProgressRequestDto(JsonObject(emptyMap()), p, 100 + p.toLong()),
                )
            }
            val rows = a.db.outbox().all(1, 7)
            assertEquals(1, rows.size)
            val op = ApiJson.decodeFromString(ProgressPutOp.serializer(), rows.single().payloadJson)
            assertEquals(30.0, op.percent, 0.0)
            assertEquals(OutboxKinds.PROGRESS_PUT, rows.single().kind)
        }

    @Test fun `a read made offline gets its real id, and the update queued behind it follows`() =
        runBlocking {
            a.shelf.setStatus(7, ReadStatus.Want, today = "2026-12-21")
            a.shelf.setStatus(7, ReadStatus.Reading, today = "2026-12-21")
            val tempId = a.db
                .personal()
                .readsOf(1, 7)
                .single()
                .id
            assertTrue(tempId < 0)
            assertEquals(
                listOf(OutboxKinds.READ_CREATE, OutboxKinds.READ_UPDATE),
                a.db
                    .outbox()
                    .all(1, 7)
                    .map { it.kind },
            )

            fake.json(
                "POST",
                "/api/v1/works/7/reads",
                """{"id":900,"work_id":7,"status":"want","created_at":5,"updated_at":6}""",
                201,
            )
            fake.json(
                "PATCH",
                "/api/v1/reads/900",
                """{"id":900,"work_id":7,"status":"reading","started_on":"2026-12-21","created_at":5,"updated_at":7}""",
            )
            assertEquals(2, a.drain().sent)

            val read = a.db
                .personal()
                .readsOf(1, 7)
                .single()
            assertEquals(900L, read.id)
            assertEquals("reading", read.status)
            assertTrue(requestsOf("PATCH").single().startsWith("/api/v1/reads/900 "))
        }

    @Test fun `a hidden work the server cannot find is shown again, and a deletion it cannot find is done`() =
        runBlocking {
            a.hidden.hide(4)
            fake.json("POST", "/api/v1/me/hidden", """{"error":"not_found","message":"No such work"}""", 404)
            a.drain()
            assertEquals("the optimistic hide is taken back", emptySet<Long>(), a.hidden.hiddenIds())

            a.bookmarks.toggle(3, 5, 20)
            val id = a.db
                .personal()
                .bookmarks(1, 3)
                .single()
                .id
            a.bookmarks.remove(id)
            fake.json("POST", "/api/v1/items/3/bookmarks", """{"error":"x","message":"x"}""", 404)
            fake.json("DELETE", "/api/v1/bookmarks/$id", """{"error":"not_found","message":"gone"}""", 404)
            val result = a.drain()
            assertEquals(0, a.db.outbox().countAll())
            assertEquals("the create was refused, the delete found nothing to delete", 1, result.sent)
        }

    @Test fun `a 401 asks the session manager and keeps the row`() =
        runBlocking {
            a.hidden.hide(4)
            fake.json("POST", "/api/v1/me/hidden", """{"error":"unauthorized","message":"no"}""", 401)
            val result = a.drain()
            assertEquals(1, result.waiting)
            assertEquals(1, a.unauthorized)
        }

    @Test fun `a review is one row that keeps changing until it goes out`() =
        runBlocking {
            a.shelf.setRating(3, 7)
            a.shelf.saveReview(3, 8, "Good")
            assertEquals(
                listOf(OutboxKinds.REVIEW_PUT),
                a.db
                    .outbox()
                    .all(1, 7)
                    .map { it.kind },
            )
            fake.json(
                "PUT",
                "/api/v1/works/3/review",
                """{"work_id":3,"body":"Good","private":true,"rating_half_stars":8,"created_at":5,"updated_at":9999999999}""",
            )
            a.drain()
            assertTrue(requestsOf("PUT").single().contains("\"rating_half_stars\":8"))
            a.shelf.saveReview(3, null, "")
            assertEquals(
                listOf(OutboxKinds.REVIEW_DELETE),
                a.db
                    .outbox()
                    .all(1, 7)
                    .map { it.kind },
            )
            assertNull(a.shelf.observeReview(3).first())
        }

    @Test fun `IdRemap replaces a number in the named fields only, also inside lists`() {
        assertEquals(
            """{"collection_id":5,"work_ids":[-3,4]}""",
            IdRemap.apply("""{"collection_id":-3,"work_ids":[-3,4]}""", setOf("collection_id"), -3, 5),
        )
        assertEquals(
            """{"work_ids":[5,4]}""",
            IdRemap.apply("""{"work_ids":[-3,4]}""", setOf("work_ids"), -3, 5),
        )
        assertNull(IdRemap.apply("""{"name":"-3","other":-3}""", setOf("collection_id"), -3, 5))
        assertNull(IdRemap.apply("not json", setOf("a"), 1, 2))
    }

    @Test fun `an outbox of unknown handlers is untouched by another login`() =
        runBlocking {
            a.outbox.enqueue(1, 99, "hidden_add", """{"work_id":1}""")
            a.hidden.hide(2)
            fake.json("POST", "/api/v1/me/hidden", """{"hidden":1}""")
            a.drain()
            assertEquals("the other user's row is still there", 1, a.db.outbox().countAll())
            assertNotNull(
                a.db
                    .outbox()
                    .all(1, 99)
                    .singleOrNull(),
            )
        }

    @Test fun `a busy server answering the folder probe keeps the add for later`() =
        runBlocking {
            a.folders.create("One", null)
            fake.json("POST", "/api/v1/collections", collectionJson(50, "One"), 201)
            a.drain()
            a.folders.addWorks(50, listOf(1, 2))
            fake.json("POST", "/api/v1/collections/50/works", """{"error":"not_found","message":"no"}""", 404)
            fake.json("GET", "/api/v1/collections/50/works", """{"error":"server_busy","message":"later"}""", 503)

            val result = a.drain()

            assertEquals(0, result.dropped)
            assertEquals(1, result.waiting)
            assertEquals(
                listOf(1L, 2L),
                a.db
                    .personal()
                    .collectionWorks(1, 50)
                    .map { it.workId },
            )
        }
}
