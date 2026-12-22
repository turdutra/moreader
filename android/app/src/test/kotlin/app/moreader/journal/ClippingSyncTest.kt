package app.moreader.journal

import app.moreader.data.api.ApiJson
import app.moreader.data.db.ClippingEntity
import app.moreader.data.db.ItemEntity
import app.moreader.data.db.WorkEntity
import app.moreader.data.journal.ClipRefusal
import app.moreader.data.journal.ClipResult
import app.moreader.data.journal.DatePrecision
import app.moreader.data.journal.PageRect
import app.moreader.data.journal.clippedVolumes
import app.moreader.data.journal.isComic
import app.moreader.data.model.ClippingKind
import app.moreader.support.AccountFixture
import app.moreader.support.FakeServer
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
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

/** Capture, the outbox and the changes feed (ADR 0023 over ADR 0015): clippings, past reads and the goal. */
@RunWith(RobolectricTestRunner::class)
class ClippingSyncTest {
    @get:Rule val folder = TemporaryFolder()
    private val fake = FakeServer()
    private lateinit var a: AccountFixture

    @Before fun setUp() {
        fake.start()
        a = AccountFixture(fake, folder.newFolder("files"))
        runBlocking {
            a.db.library().upsertWorks(
                listOf(
                    WorkEntity(
                        1,
                        3,
                        "Akira",
                        null,
                        """[{"id":1,"name":"Otomo","role":"author"}]""",
                        "/api/v1/works/3/cover",
                        ",comic,",
                        false,
                        null,
                        null,
                        null,
                        null,
                        null,
                        "akira",
                        "akira",
                        1,
                    ),
                ),
            )
            a.db.library().upsertItems(listOf(ItemEntity(1, 5, 3, 1, "comic", 1, false, 1, null, 100)))
        }
    }

    @After fun tearDown() {
        a.close()
        fake.stop()
    }

    private fun sent() = fake.requests.map { "${it.method} ${it.url.encodedPath}" }

    private fun bodyOf(path: String) =
        ApiJson
            .parseToJsonElement(
                fake.requests
                    .last { it.url.encodedPath == path }
                    .body!!
                    .utf8(),
            ).jsonObject

    private fun answer(
        id: String,
        updatedAt: Long = a.seconds,
        note: String? = null,
    ) = """{"id":"$id","work_id":3,"item_id":5,"item_kind":"comic","kind":"region","page_index":4,""" +
        """"rect":{"x":0.1,"y":0.2,"w":0.3,"h":0.4},""" + (if (note != null) "\"note\":\"$note\"," else "") +
        """"created_at":1,"updated_at":$updatedAt}"""

    @Test fun `a region saved offline is there at once and goes out with its own id`() =
        runBlocking {
            val id = (a.clippings.saveRegion(5, 4, PageRect(0.1, 0.2, 0.3, 0.4)) as ClipResult.Saved).id
            val shown = a.clippings
                .observeAll()
                .first()
                .single()
            assertEquals(ClippingKind.Region, shown.kind)
            assertEquals(3L, shown.workId)
            assertEquals(4, shown.pageIndex)
            // The journal can name the book without the server.
            assertEquals(
                "Akira",
                a.journal
                    .observe()
                    .first()
                    .book(3)
                    .title,
            )

            // Offline: the row waits.
            fake.on("POST", "/api/v1/items/5/clippings") { FakeServer.jsonResponse("{}", 503) }
            assertEquals(0, a.drain().sent)

            fake.on("POST", "/api/v1/items/5/clippings") { FakeServer.jsonResponse(answer(id), 201) }
            assertEquals(1, a.drain().sent)
            val body = bodyOf("/api/v1/items/5/clippings")
            assertEquals(id, body["id"]!!.jsonPrimitive.content)
            assertEquals("region", body["kind"]!!.jsonPrimitive.content)
            assertEquals("4", body["page_index"]!!.jsonPrimitive.content)
            assertEquals("0.3", body["rect"]!!.jsonObject["w"]!!.jsonPrimitive.content)
        }

    @Test fun `a note and a removal follow the clipping`() =
        runBlocking {
            val id = (a.clippings.savePage(5, 0) as ClipResult.Saved).id
            a.clippings.setNote(id, "  the bike  ")
            a.clippings.remove(id)
            fake.on("POST", "/api/v1/items/5/clippings") { FakeServer.jsonResponse(answer(id), 201) }
            fake.on("PATCH", "/api/v1/clippings/$id") { FakeServer.jsonResponse(answer(id, note = "the bike")) }
            fake.on("DELETE", "/api/v1/clippings/$id") { FakeServer.jsonResponse("", 204) }
            assertEquals(3, a.drain().sent)
            assertEquals(
                listOf("POST /api/v1/items/5/clippings", "PATCH /api/v1/clippings/$id", "DELETE /api/v1/clippings/$id"),
                sent(),
            )
            val patch = fake.requests
                .single { it.method == "PATCH" }
                .body!!
                .utf8()
            assertEquals(
                "the bike",
                ApiJson
                    .parseToJsonElement(patch)
                    .jsonObject["note"]!!
                    .jsonPrimitive.content,
            )
        }

    @Test fun `a moment is saved with its note`() =
        runBlocking {
            a.db.library().upsertItems(listOf(ItemEntity(1, 6, 3, 1, "audio", 1, false, 1, null, 100)))

            a.clippings.saveMoment(6, 10.0, 30.0, "  the storm  ")

            assertEquals(
                "the storm",
                a.clippings
                    .observeItem(6)
                    .first()
                    .single()
                    .note,
            )
        }

    @Test fun `a highlight saved again adds its note to the clipping's, once`() =
        runBlocking {
            val locator = ApiJson.parseToJsonElement("""{"href":"ch1","text":{"highlight":"a fine line"}}""") as JsonObject
            a.clippings.saveQuote(5, locator, "hl-1", "first")
            a.clippings.saveQuote(5, locator, "hl-1", "second")
            a.clippings.saveQuote(5, locator, "hl-1", "second")

            assertEquals(
                "first\nsecond",
                a.clippings
                    .observeItem(5)
                    .first()
                    .single()
                    .note,
            )
        }

    @Test fun `a save asked twice with one id is stored and queued once`() =
        runBlocking {
            a.clippings.savePage(5, 2, "one", id = "same")
            a.clippings.savePage(5, 2, "one", id = "same")

            assertEquals(
                1,
                a.clippings
                    .observeItem(5)
                    .first()
                    .size,
            )
            assertEquals(
                1,
                a.db
                    .outbox()
                    .all(1, 7)
                    .size,
            )
        }

    @Test fun `a save goes on when whoever asked has gone, and its answer waits`() =
        runBlocking {
            val asked = a.clippings.start("same", this) { a.clippings.savePage(5, 0, id = "same") }

            assertEquals(asked, a.clippings.running("same"))
            assertEquals(ClipResult.Saved("same"), asked.await())
            a.clippings.taken("same")
            assertNull(a.clippings.running("same"))
        }

    @Test fun `the journal keeps the series of clipped books the library never listed`() =
        runBlocking {
            fun entry(
                id: Int,
                index: Int,
                extra: String,
            ) = """{"id":"c$id","work_id":$id,"kind":"page","created_at":1,"updated_at":1,"page_index":0,""" +
                """"work":{"id":$id,"title":"Vol $index","authors":[],$extra}}"""

            val series = """"series":{"id":8,"name":"Akira","index":"""
            fake.json(
                "GET",
                "/api/v1/me/journal",
                """{"total":0,"limit":200,"offset":0,"items":[],"reading_now":[],"reviews_without_read":[],"years":[]}""",
            )
            fake.json(
                "GET",
                "/api/v1/me/clippings",
                """{"total":2,"limit":200,"offset":0,"items":[""" +
                    entry(41, 1, """${series}1},"kinds":["comic"]""") + "," +
                    entry(42, 2, """"gone":true,${series}2},"kinds":["comic"]""") + "]}",
            )
            a.db.journal().upsertClipping(clippingOf(41))
            a.db.journal().upsertClipping(clippingOf(42))

            assertTrue(a.journal.refreshBooks())
            val data = a.journal.observe().first()

            assertEquals(listOf(41L, 42L), data.clippedVolumes(42))
            assertEquals("Akira", data.book(41).seriesName)
            assertTrue(data.isComic(42))
            assertTrue(data.book(42).gone)
        }

    @Test fun `an older server's journal leaves the series to the library cache`() =
        runBlocking {
            fake.json(
                "GET",
                "/api/v1/me/journal",
                """{"total":0,"limit":200,"offset":0,"items":[],"reading_now":[],"reviews_without_read":[],"years":[]}""",
            )
            fake.json(
                "GET",
                "/api/v1/me/clippings",
                """{"total":1,"limit":200,"offset":0,"items":[{"id":"c3","work_id":3,"kind":"page","created_at":1,""" +
                    """"updated_at":1,"work":{"id":3,"title":"Akira","authors":[]}}]}""",
            )
            a.db.journal().upsertClipping(clippingOf(3))

            assertTrue(a.journal.refreshBooks())

            assertTrue(
                a.journal
                    .observe()
                    .first()
                    .isComic(3),
            )
        }

    private fun clippingOf(workId: Long) =
        ClippingEntity(
            1,
            "c$workId",
            workId,
            null,
            "comic",
            "page",
            null,
            null,
            null,
            0,
            null,
            null,
            null,
            null,
            null,
            null,
            null,
            1,
            1,
            false,
        )

    @Test fun `saving the same highlight twice keeps one quote`() =
        runBlocking {
            val locator = ApiJson.parseToJsonElement("""{"href":"ch1","text":{"highlight":"a fine line"}}""") as JsonObject
            val first = a.clippings.saveQuote(5, locator, "hl-1") as ClipResult.Saved
            val second = a.clippings.saveQuote(5, locator, "hl-1") as ClipResult.Saved
            assertEquals(first.id, second.id)
            assertEquals(
                "a fine line",
                a.clippings
                    .observeAll()
                    .first()
                    .single()
                    .quote,
            )
            val long = ApiJson.parseToJsonElement("""{"href":"ch1","text":{"highlight":"${"x".repeat(5000)}"}}""") as JsonObject
            assertEquals(ClipResult.Refused(ClipRefusal.TextTooLong), a.clippings.saveQuote(5, long))
        }

    @Test fun `an older server without clippings keeps them and does not hold back anything else`() =
        runBlocking {
            a.clippings.savePage(5, 0)
            // The item is there, the route is not.
            fake.json(
                "GET",
                "/api/v1/items/5",
                """{"id":5,"work_id":3,"work_title":"Akira","authors":[],"library_id":1,"kind":"comic","files_count":1,"missing":false}""",
            )
            a.shelf.saveReview(3, 8, "good")
            fake.json(
                "PUT",
                "/api/v1/works/3/review",
                """{"work_id":3,"body":"good","rating_half_stars":8,"created_at":1,"updated_at":2}""",
            )
            val result = a.drain()
            assertEquals(1, result.sent)
            assertEquals(1, result.waiting)
            assertEquals(
                1,
                a.clippings
                    .observeAll()
                    .first()
                    .size,
            )
        }

    @Test fun `the feed brings clippings made elsewhere, their removal, and the precision of a date`() =
        runBlocking {
            fun feed(
                clippings: String,
                reads: String = "",
                resync: Boolean = false,
            ) {
                fake.json(
                    "GET",
                    "/api/v1/me/changes",
                    """{"server_time":100,"resync":$resync,"reviews":[],"reads":[$reads],"collections":[],"collection_works":[],""" +
                        """"hidden_works":[],"annotations":[],"clippings":[$clippings]}""",
                )
                fake.json("GET", "/api/v1/progress", """{"server_time":100,"progress":[]}""")
            }
            feed(
                answer("remote-1").dropLast(1) + ""","deleted":false}""",
                """{"id":8,"work_id":3,"status":"finished","finished_on":"2024-07-01","date_precision":"month",""" +
                    """"created_at":1,"updated_at":2,"deleted":false}""",
            )
            a.sync.sync()
            assertEquals(
                "remote-1",
                a.clippings
                    .observeAll()
                    .first()
                    .single()
                    .id,
            )
            val entry = a.journal
                .observe()
                .first()
                .journal.timeline
                .single()
            assertEquals(DatePrecision.Month, entry.read!!.precision)
            assertEquals(1, entry.clippings)

            feed(answer("remote-1", a.seconds + 1).dropLast(1) + ""","deleted":true}""")
            a.sync.sync()
            assertTrue(
                a.clippings
                    .observeAll()
                    .first()
                    .isEmpty(),
            )

            feed("", resync = true)
            a.sync.sync()
            assertTrue(
                a.journal
                    .observe()
                    .first()
                    .journal.isEmpty,
            )
        }

    @Test fun `a resync keeps the clippings the server has not heard of yet`() =
        runBlocking {
            val unsent = (a.clippings.savePage(5, 0) as ClipResult.Saved).id
            fake.on("POST", "/api/v1/items/5/clippings") { FakeServer.jsonResponse("{}", 503) }
            fake.json(
                "GET",
                "/api/v1/me/changes",
                """{"server_time":100,"resync":true,"reviews":[],"reads":[],"collections":[],"collection_works":[],""" +
                    """"hidden_works":[],"annotations":[],"clippings":[]}""",
            )
            fake.json("GET", "/api/v1/progress", """{"server_time":100,"progress":[]}""")
            a.sync.sync()
            assertEquals(
                listOf(unsent),
                a.clippings
                    .observeAll()
                    .first()
                    .map { it.id },
            )
        }

    @Test fun `I read this before makes the read and the review at once, offline, and takes the server's ids`() =
        runBlocking {
            a.shelf.addPastRead(3, 9, "Long ago", 2011, 6)
            val before = a.journal
                .observe()
                .first()
                .journal.timeline
                .single()
            assertTrue(before.read!!.id < 0)
            assertEquals("2011-06-01", before.read!!.finishedOn)
            assertEquals(DatePrecision.Month, before.read!!.precision)
            assertEquals("Long ago", before.review!!.body)

            fake.json(
                "POST",
                "/api/v1/works/3/journal-review",
                """{"read":{"id":41,"work_id":3,"status":"finished","finished_on":"2011-06-01","date_precision":"month",""" +
                    """"created_at":1,"updated_at":2},"review":{"work_id":3,"body":"Long ago","rating_half_stars":9,""" +
                    """"created_at":1,"updated_at":2}}""",
                201,
            )
            assertEquals(1, a.drain().sent)
            val body = bodyOf("/api/v1/works/3/journal-review")
            assertEquals("2011", body["year"]!!.jsonPrimitive.content)
            assertEquals("6", body["month"]!!.jsonPrimitive.content)
            assertEquals(
                41L,
                a.journal
                    .observe()
                    .first()
                    .journal.timeline
                    .single()
                    .read!!
                    .id,
            )
        }

    @Test fun `I don't remember files the book under Earlier and sends no date`() =
        runBlocking {
            a.shelf.addPastRead(3, null, "Some time", null, null)
            val entry = a.journal
                .observe()
                .first()
                .journal.timeline
                .single()
            assertNull(entry.date)
            fake.on("POST", "/api/v1/works/3/journal-review") { FakeServer.jsonResponse("""{"error":"read_exists"}""", 409) }
            fake.json("PUT", "/api/v1/works/3/review", """{"work_id":3,"body":"Some time","created_at":1,"updated_at":2}""")
            assertEquals(1, a.drain().sent)
            assertTrue("year" !in bodyOf("/api/v1/works/3/journal-review"))
            // The server has a read already: the local one goes, the server's comes with the next pull.
            assertTrue(
                a.journal
                    .observe()
                    .first()
                    .journal.timeline
                    .isEmpty(),
            )
            assertEquals(
                "Some time",
                a.shelf
                    .observeReview(3)
                    .first()!!
                    .body,
            )
        }

    @Test fun `the reading goal shows at once and is sent once`() =
        runBlocking {
            a.journal.setGoal(2026, 12)
            a.journal.setGoal(2026, 20)
            assertEquals(
                20L,
                a.journal
                    .observeSummary(2026)
                    .first()!!
                    .goal,
            )
            fake.json("PUT", "/api/v1/me/reading-goals/2026", """{"year":2026,"books":20}""")
            assertEquals(1, a.drain().sent)
            assertEquals("20", bodyOf("/api/v1/me/reading-goals/2026")["books"]!!.jsonPrimitive.content)
        }

    @Test fun `books never browsed here get their names from the journal for the next time offline`() =
        runBlocking {
            val credits = """[{"id":2,"name":"Lem","role":"author"}]"""
            val work = """{"id":9,"title":"Solaris","authors":$credits,"cover_url":"/api/v1/works/9/cover"}"""
            val reading = """{"item_id":90,"item_kind":"epub","percent":12.0,"updated_at":7}"""
            val entry =
                """{"read":{"id":1,"work_id":9,"status":"reading","created_at":1,"updated_at":1},"work":$work,""" +
                    """"has_review":false,"clippings":0,"progress":$reading}"""
            fake.json(
                "GET",
                "/api/v1/me/journal",
                """{"total":0,"limit":200,"offset":0,"items":[],"reading_now":[$entry],"reviews_without_read":[],"years":[]}""",
            )
            fake.json("GET", "/api/v1/me/clippings", """{"total":0,"limit":200,"offset":0,"items":[]}""")
            assertTrue(a.journal.refreshBooks())
            a.db.personal().upsertRead(
                app.moreader.data.db
                    .ReadEntity(1, 1, 9, "reading", null, null, null, 1, 1, false),
            )
            val data = a.journal.observe().first()
            assertEquals("Solaris", data.book(9).title)
            assertEquals("Lem", data.book(9).authors)
            assertEquals(
                12.0,
                data.journal.readingNow
                    .single()
                    .progress!!
                    .percent,
                0.0,
            )
        }
}
