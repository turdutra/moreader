package app.moreader.sync

import app.moreader.data.api.ApiJson
import app.moreader.data.api.PageInfoDto
import app.moreader.data.api.PutProgressRequestDto
import app.moreader.data.api.PutProgressResult
import app.moreader.data.db.DownloadEntity
import app.moreader.data.db.ItemEntity
import app.moreader.data.db.WorkEntity
import app.moreader.data.download.AdoptResult
import app.moreader.data.download.DownloadManifest
import app.moreader.data.download.DownloadState
import app.moreader.data.download.ManifestFile
import app.moreader.data.model.ReadStatus
import app.moreader.data.outbox.GivenUp
import app.moreader.data.outbox.OutboxGroup
import app.moreader.data.reading.ReadingChunk
import app.moreader.data.reading.ReadingOutbox
import app.moreader.data.sync.LostChanges
import app.moreader.data.sync.SyncResult
import app.moreader.support.AccountFixture
import app.moreader.support.FakeServer
import app.moreader.support.Json
import app.moreader.support.PlainTestApplication
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File

/**
 * A server restored from an older copy (ADR 0038). The copy knows items up to 50 and works up to 20 and has everything
 * up to second 1000; this phone synced at 2000, so what it holds from in between is only here.
 */
@Config(application = PlainTestApplication::class)
@RunWith(RobolectricTestRunner::class)
class RestoredTest {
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

    private val personal get() = a.db.personal()

    private class Feed(
        val reviews: String = "",
        val reads: String = "",
        val collections: String = "",
        val members: String = "",
        val hidden: String = "",
        val annotations: String = "",
        val clippings: String = "",
        val progress: String = "",
    )

    private fun changes(
        time: Long,
        feed: Feed,
        restored: Boolean,
    ) = """{"server_time":$time,"reviews":[${feed.reviews}],"reads":[${feed.reads}],"collections":[${feed.collections}],""" +
        """"collection_works":[${feed.members}],"hidden_works":[${feed.hidden}],"annotations":[${feed.annotations}],""" +
        """"clippings":[${feed.clippings}],"resync":false""" +
        (if (restored) ""","restored":{"known_until":1000,"known_item":50,"known_work":20}""" else "") + "}"

    private fun serve(
        time: Long,
        feed: Feed,
        restored: Boolean = false,
    ) {
        fake.on("GET", "/api/v1/me/changes") { r ->
            // Told only to who comes with a time from before the restore.
            val lost = restored && r.url.queryParameter("since") == "2000"
            FakeServer.jsonResponse(changes(time, feed, lost))
        }
        fake.json("GET", "/api/v1/progress", """{"server_time":$time,"progress":[${feed.progress}]}""")
    }

    /** The phone has [before] from the server of old; now it syncs with the restored one, which has [after]. */
    private suspend fun restore(
        before: Feed,
        after: Feed = Feed(),
        meanwhile: suspend () -> Unit = {},
    ): SyncResult {
        serve(2000, before)
        a.sync.sync()
        meanwhile()
        serve(3000, after, restored = true)
        fake.requests.clear()
        return a.sync.sync()
    }

    private suspend fun question() = a.lost.observe().first()

    private suspend fun answer(send: Boolean) = a.lost.answer(question()!!.id, send)

    /** What was sent since the restore, as `METHOD path body`. */
    private fun sent() =
        fake.requests
            .filter { it.method != "GET" }
            .map { "${it.method} ${it.url.encodedPath.removePrefix("/api/v1")} ${it.body?.utf8().orEmpty()}".trim() }

    private fun body(text: String): JsonObject = ApiJson.parseToJsonElement(text.substring(text.indexOf('{'))).jsonObject

    private fun review(
        work: Long,
        body: String,
        at: Long,
        deleted: Boolean = false,
    ) = """{"work_id":$work,"body":"$body","private":true,"rating_half_stars":8,"created_at":1,"updated_at":$at,"deleted":$deleted}"""

    private fun read(
        id: Long,
        work: Long,
        status: String,
        at: Long,
        dates: String = "",
        created: Long = at,
        deleted: Boolean = false,
    ) = """{"id":$id,"work_id":$work,"status":"$status",$dates"created_at":$created,"updated_at":$at,"deleted":$deleted}"""

    private fun shelf(
        id: Long,
        name: String,
        at: Long,
        parent: Long? = null,
        ordered: Boolean = false,
        created: Long = at,
        deleted: Boolean = false,
    ) = """{"id":$id,"name":"$name","kind":"folder","ordered":$ordered,"visibility":"private","position":0,""" +
        (if (parent != null) """"parent_id":$parent,""" else "") + """"created_at":$created,"updated_at":$at,"deleted":$deleted}"""

    private fun member(
        shelf: Long,
        work: Long,
        at: Long,
        position: Int = 0,
        deleted: Boolean = false,
    ) = """{"collection_id":$shelf,"work_id":$work,"position":$position,"added_at":$at,"updated_at":$at,"deleted":$deleted}"""

    private fun highlight(
        id: String,
        item: Long,
        at: Long,
        note: String = "n",
        deleted: Boolean = false,
        locator: String = """{"href":"a.xhtml"}""",
    ) = """{"id":"$id","item_id":$item,"kind":"highlight","locator":$locator,"color":"yellow","note":"$note",""" +
        """"created_at":$at,"updated_at":$at,"deleted":$deleted}"""

    private fun quote(
        id: String,
        work: Long,
        item: Long,
        at: Long,
    ) = """{"id":"$id","work_id":$work,"item_id":$item,"kind":"quote","quote":"q","locator":{"href":"a.xhtml"},""" +
        """"created_at":$at,"updated_at":$at,"deleted":false}"""

    private fun place(
        item: Long,
        percent: Double,
        at: Long,
        device: Long = 1,
        locator: String = """{"href":"p$percent"}""",
    ) = """{"item_id":$item,"locator":$locator,"percent":$percent,"updated_at":$at,"changed_at":$at,"device_id":$device}"""

    private fun work(
        id: Long,
        title: String = "New",
        chapter: Double? = null,
    ) = WorkEntity(
        1,
        id,
        title,
        null,
        """[{"id":3,"name":"Ann","role":"author"}]""",
        null,
        ",epub,",
        false,
        null,
        null,
        null,
        null,
        null,
        title,
        title,
        1,
        chapterNumber = chapter,
    )

    private fun item(
        id: Long,
        work: Long,
        kind: String = "epub",
        pages: Int? = null,
    ) = ItemEntity(1, id, work, 1, kind, 1, false, 1, null, pages)

    /** The server has a book [id] with the item [item] of that name (again). */
    private fun found(
        id: Long,
        item: Long,
        title: String = "New",
        kind: String = "epub",
    ) {
        fake.json("GET", "/api/v1/works", Json.page(1, 0, Json.work(id, title, authors = "Ann")))
        fake.json(
            "GET",
            "/api/v1/works/$id",
            """{"id":$id,"title":"$title","authors":[],"locked_fields":[],"created_at":1,"updated_at":1,"items":[""" +
                """{"id":$item,"library_id":1,"kind":"$kind","files_count":1,"missing":false,"added_at":1}]}""",
        )
    }

    // ---- the question ----

    @Test fun `what the server lost is asked about, and nothing is sent before the answer`() =
        runBlocking {
            val before =
                Feed(
                    reviews = review(5, "old", 500) + "," + review(6, "lost", 1500),
                    reads = read(3, 6, "finished", 1500, """"finished_on":"2026-12-30","""),
                    annotations = highlight("h-1", 12, 1600),
                    clippings = quote("q-1", 6, 12, 1600),
                    hidden = """{"work_id":7,"created_at":1700,"updated_at":1700,"deleted":false}""",
                    progress = place(12, 60.0, 1800),
                )
            val result = restore(before, Feed(reviews = review(5, "old", 500), progress = place(12, 10.0, 900))) as SyncResult.Done

            assertTrue(result.resynced)
            a.drain()
            assertEquals(emptyList<String>(), sent())
            val question = question()!!
            assertEquals(1000L, question.until)
            assertEquals(
                mapOf(
                    OutboxGroup.Reviews to 2,
                    OutboxGroup.Marks to 1,
                    OutboxGroup.Clippings to 1,
                    OutboxGroup.Positions to 1,
                    OutboxGroup.Hidden to 1,
                ),
                question.counts,
            )
            assertEquals(0, question.waitForBooks)
            // Until then this phone shows what the server has.
            assertNull(personal.review(1, 6))
            assertEquals(10.0, personal.progress(1, 12)!!.percent, 0.0)
            assertEquals(3000L, personal.syncState(1, 7)!!.changesSince)
        }

    @Test fun `yes sends it all, as any other change`() =
        runBlocking {
            restore(
                Feed(
                    reviews = review(6, "lost", 1500),
                    reads = read(3, 6, "finished", 1500, """"finished_on":"2026-12-30","""),
                    annotations = highlight("h-1", 12, 1600, note = "mine"),
                    clippings = quote("q-1", 6, 12, 1600),
                    hidden = """{"work_id":7,"created_at":1700,"updated_at":1700,"deleted":false}""",
                    progress = place(12, 60.0, 1800),
                ),
                // Another device's place, older: nobody moved it since.
                Feed(progress = place(12, 10.0, 900, device = 9)),
            )
            answer(send = true)

            assertNull(question())
            assertEquals(
                "lost",
                a.shelf
                    .observeReview(6)
                    .first()!!
                    .body,
            )
            assertEquals(
                ReadStatus.Finished,
                a.shelf
                    .observeReads(6)
                    .first()
                    .single()
                    .status,
            )
            assertEquals("mine", personal.annotation(1, "h-1")!!.note)
            assertEquals(60.0, personal.progress(1, 12)!!.percent, 0.0)
            fake.json("GET", "/api/v1/items/12/progress", place(12, 10.0, 900, device = 9))
            fake.json("PUT", "/api/v1/items/12/progress", place(12, 60.0, 1800))
            a.drain()

            val sent = sent().associateBy { it.substringBefore(" {") }
            assertEquals("\"lost\"", body(sent.getValue("PUT /works/6/review"))["body"].toString())
            assertEquals("\"2026-12-30\"", body(sent.getValue("POST /works/6/reads"))["finished_on"].toString())
            assertEquals("\"h-1\"", body(sent.getValue("POST /items/12/annotations"))["id"].toString())
            assertEquals("\"q-1\"", body(sent.getValue("POST /items/12/clippings"))["id"].toString())
            assertEquals("[7]", body(sent.getValue("POST /me/hidden"))["work_ids"].toString())
            assertEquals("60.0", body(sent.getValue("PUT /items/12/progress"))["percent"].toString())
            assertEquals(6, sent.size)
        }

    @Test fun `no leaves the server's, for good`() =
        runBlocking {
            restore(Feed(reviews = review(6, "lost", 1500)))
            answer(send = false)
            assertNull(question())
            a.sync.sync()
            a.drain()
            assertEquals(emptyList<String>(), sent())
            assertNull(a.shelf.observeReview(6).first())
            assertNull(a.db.journal().cache(1, LostChanges.KEY))
        }

    @Test fun `with nothing lost there is nothing to ask`() =
        runBlocking {
            val same =
                Feed(
                    reviews = review(6, "there", 1500),
                    collections = shelf(3, "A", 1500),
                    members = member(3, 6, 1500),
                    annotations = highlight("h-1", 12, 1600),
                    progress = place(12, 60.0, 1800),
                )
            restore(same, same)
            assertNull(question())
            assertNull(a.db.journal().cache(1, LostChanges.KEY))
            assertEquals(
                "there",
                a.shelf
                    .observeReview(6)
                    .first()!!
                    .body,
            )
        }

    @Test fun `what was changed on the server after the restore stays`() =
        runBlocking {
            restore(
                Feed(reviews = review(6, "lost", 1500), annotations = highlight("h-1", 12, 1600, "lost"), progress = place(12, 60.0, 1800)),
                Feed(reviews = review(6, "new", 2500), annotations = highlight("h-1", 12, 2500, "new"), progress = place(12, 70.0, 2500)),
            )
            assertNull(question())
            assertEquals(
                "new",
                a.shelf
                    .observeReview(6)
                    .first()!!
                    .body,
            )
        }

    @Test fun `what somebody wrote between the question and the answer stays`() =
        runBlocking {
            restore(Feed(reviews = review(6, "lost", 1500)))
            a.shelf.saveReview(6, 4, "written since")
            answer(send = true)
            assertEquals(
                "written since",
                a.shelf
                    .observeReview(6)
                    .first()!!
                    .body,
            )
            a.drain()
            assertEquals(listOf("\"written since\""), sent().map { body(it)["body"].toString() })
        }

    @Test fun `removals and edits are sent as such`() =
        runBlocking {
            restore(
                Feed(
                    reviews = review(6, "x", 1500, deleted = true),
                    reads = read(3, 6, "finished", 1500, """"finished_on":"2026-12-30",""", created = 10),
                    collections = shelf(4, "Renamed", 1500, created = 10) + "," + shelf(5, "Gone", 1500, created = 11, deleted = true),
                    members = member(4, 6, 1500, deleted = true),
                    annotations = highlight("h-1", 12, 1600, "x", deleted = true) + "," + highlight("h-2", 12, 1600, "edited"),
                ),
                Feed(
                    reviews = review(6, "x", 900),
                    reads = read(3, 6, "reading", 900, """"started_on":"2026-12-01",""", created = 10),
                    collections = shelf(4, "Old", 900, created = 10) + "," + shelf(5, "Gone", 900, created = 11),
                    members = member(4, 6, 900),
                    annotations = highlight("h-1", 12, 900, "x") + "," + highlight("h-2", 12, 900, "first"),
                ),
            )
            assertEquals(
                mapOf(OutboxGroup.Reviews to 2, OutboxGroup.Marks to 2, OutboxGroup.Folders to 3),
                question()!!.counts,
            )
            answer(send = true)
            fake.json("GET", "/api/v1/collections", "[]") // asked before a shelf goes: nothing is inside
            a.drain()
            val sent = sent()
            assertTrue(sent.toString(), "DELETE /works/6/review" in sent)
            assertTrue(sent.toString(), "DELETE /annotations/h-1" in sent)
            assertTrue(sent.toString(), sent.any { it.startsWith("PATCH") && it.contains("h-2") && it.contains("edited") })
            assertTrue(sent.toString(), sent.any { it.startsWith("PATCH") && it.contains("/reads/3 ") && it.contains("2026-12-30") })
            assertTrue(sent.toString(), sent.any { it.startsWith("PATCH") && it.contains("/collections/4 ") && it.contains("Renamed") })
            assertTrue(sent.toString(), "DELETE /collections/4/works/6" in sent)
            assertTrue(sent.toString(), "DELETE /collections/5" in sent)
        }

    @Test fun `a number that was given again is not the same read or folder`() =
        runBlocking {
            restore(
                Feed(reads = read(3, 6, "finished", 1500, """"finished_on":"2026-12-30","""), collections = shelf(4, "Mine", 1500)),
                // Made after the restore, by the web.
                Feed(reads = read(3, 8, "want", 2600), collections = shelf(4, "Other", 2600)),
            )
            answer(send = true)
            assertEquals("want", personal.read(1, 3)!!.status)
            assertEquals("Other", personal.collection(1, 4)!!.name)
            assertEquals(
                1,
                a.shelf
                    .observeReads(6)
                    .first()
                    .size,
            )
            assertEquals(setOf("Mine", "Other"), personal.collections(1).map { it.name }.toSet())
        }

    @Test fun `a read of a month keeps how little is known of it`() =
        runBlocking {
            fake.json(
                "POST",
                "/api/v1/works/6/reads",
                """{"id":77,"work_id":6,"status":"finished","finished_on":"2026-11-01","created_at":1,"updated_at":1}""",
                201,
            )
            restore(Feed(reads = read(3, 6, "finished", 1500, """"finished_on":"2026-11-01","date_precision":"month",""")))
            answer(send = true)
            a.drain()
            assertEquals(2, sent().size)
            assertTrue(sent()[1], sent()[1].startsWith("PATCH") && sent()[1].contains("/reads/77 "))
            assertEquals("\"month\"", body(sent()[1])["date_precision"].toString())
        }

    @Test fun `a second phone does not make twice what the first sent back`() =
        runBlocking {
            restore(
                Feed(
                    reads = read(3, 6, "finished", 1500, """"finished_on":"2026-12-30","""),
                    collections = shelf(4, "Mine", 1500),
                    members = member(4, 6, 1500),
                    annotations = highlight("h-1", 12, 1600),
                ),
                Feed(
                    reads = read(9, 6, "finished", 2600, """"finished_on":"2026-12-30","""),
                    collections = shelf(8, "Mine", 2600),
                    members = member(8, 6, 2600),
                    annotations = highlight("h-1", 12, 2600),
                ),
            )
            question()?.let { answer(send = true) }
            a.drain()
            assertEquals(emptyList<String>(), sent())
            assertEquals(listOf(8L), personal.collections(1).map { it.id })
        }

    // ---- what was not sent yet ----

    @Test fun `what this phone had not sent goes without a question`() =
        runBlocking {
            restore(Feed(reviews = review(6, "lost", 1500))) {
                fake.json("PUT", "/api/v1/works/9/review", """{"error":"restored","message":"sync first"}""", 412)
                a.shelf.saveReview(9, 6, "offline")
                a.drain()
                assertEquals(
                    "it waits",
                    1,
                    a.db
                        .outbox()
                        .all(1, 7)
                        .size,
                )
                assertTrue(a.restoresHeard > 0)
            }
            fake.requests.clear()
            assertEquals("the lost one is asked about, not that", mapOf(OutboxGroup.Reviews to 1), question()!!.counts)
            a.drain()
            assertEquals(listOf("\"offline\""), sent().map { body(it)["body"].toString() })
            assertEquals("3000", fake.requests.last { it.method == "PUT" }.headers["moreader-synced"])
        }

    @Test fun `a write says when this phone synced, and a refused position stays`() =
        runBlocking {
            serve(2000, Feed())
            a.sync.sync()
            fake.json("GET", "/api/v1/items/12/progress", "null")
            fake.json("PUT", "/api/v1/items/12/progress", """{"error":"restored","message":"sync first"}""", 412)
            fake.requests.clear()
            val result = a.progress.put(12, PutProgressRequestDto(JsonObject(emptyMap()), 5.0, 1900))
            assertTrue(result is PutProgressResult.Saved)
            assertTrue(a.progress.unsent(12))
            assertEquals("2000", fake.requests.single { it.method == "PUT" }.headers["moreader-synced"])
            assertNull(fake.requests.first { it.method == "GET" }.headers["moreader-synced"])
        }

    @Test fun `a waiting position is sent against the place the server went back to`() =
        runBlocking {
            restore(Feed(progress = place(12, 50.0, 1800, device = 9)), Feed(progress = place(12, 10.0, 900, device = 9))) {
                fake.json("GET", "/api/v1/items/12/progress", """{"error":"internal","message":"x"}""", 500)
                a.progress.startReading(12)
                a.progress.put(12, PutProgressRequestDto(ApiJson.parseToJsonElement("""{"href":"p60"}""").jsonObject, 60.0, 1900))
            }
            assertNull(question())
            fake.json("GET", "/api/v1/items/12/progress", place(12, 10.0, 900, device = 9))
            fake.json("PUT", "/api/v1/items/12/progress", place(12, 60.0, 1900))
            a.drain()
            assertFalse("nobody has to be asked", a.progress.unsent(12))
            assertEquals(1, sent().count { it.startsWith("PUT /items/12/progress") })
        }

    // ---- books the copy does not know ----

    @Test fun `a book with a later id waits until the server has it again, under whatever id`() =
        runBlocking {
            // Work 25 and item 60 are another book on the restored server: only the name tells.
            fake.json("GET", "/api/v1/works", Json.page(1, 0, Json.work(25, "Another", authors = "Ann")))
            restore(
                Feed(
                    reviews = review(25, "lost", 1500),
                    annotations = highlight("h-1", 60, 1600),
                    clippings = quote("q-1", 25, 60, 1600),
                    progress = place(60, 60.0, 1800),
                ),
            ) {
                a.db.library().upsertWorks(listOf(work(25)))
                a.db.library().upsertItems(listOf(item(60, 25)))
            }
            assertEquals(4, question()!!.waitForBooks)
            answer(send = true)
            a.sync.sync()
            a.drain()
            assertEquals("not to the book that has the id now", emptyList<String>(), sent())

            found(31, 72)
            a.sync.sync()
            fake.json("GET", "/api/v1/items/72/progress", "null")
            a.drain()
            assertEquals(
                setOf("PUT /works/31/review", "POST /items/72/annotations", "POST /items/72/clippings", "PUT /items/72/progress"),
                sent().map { it.substringBefore(" {") }.toSet(),
            )
            assertNull("nothing is left to wait", a.db.journal().cache(1, LostChanges.KEY))
        }

    @Test fun `reading time for a book with a later id goes to its new id, to the reading route`() =
        runBlocking {
            fake.json("GET", "/api/v1/works", Json.page(1, 0, Json.work(25, "Another", authors = "Ann")))
            fake.json("POST", "/api/v1/items/60/reading", """{"error":"restored","message":"sync first"}""", 412)
            restore(Feed()) {
                a.db.library().upsertWorks(listOf(work(25)))
                a.db.library().upsertItems(listOf(item(60, 25)))
                ReadingOutbox(a.outbox).enqueue(1, 7, 60, ReadingChunk(1_700_000_000, 42, 310, "r-1"))
            }
            // The attempt before the sync was refused (412): count what goes out after it.
            fake.requests.clear()
            a.sync.sync()
            a.drain()
            assertEquals("not to the book that has the id now", emptyList<String>(), sent())

            found(31, 72)
            a.sync.sync()
            fake.json("POST", "/api/v1/items/72/reading", """{"id":1,"item_id":72,"seconds":42,"started_at":1700000000}""", 201)
            a.drain()
            val request = sent().single()
            assertTrue(request, request.startsWith("POST /items/72/reading "))
            assertTrue(request, """"words":310""" in request)
        }

    @Test fun `two books of the same name are not told apart`() =
        runBlocking {
            fake.json("GET", "/api/v1/works", Json.page(2, 0, Json.work(31, "New", authors = "Ann"), Json.work(32, "New", authors = "Ann")))
            restore(Feed(reviews = review(25, "lost", 1500))) { a.db.library().upsertWorks(listOf(work(25))) }
            answer(send = true)
            a.drain()
            assertEquals(emptyList<String>(), sent())
        }

    @Test fun `a book that never comes back is told of after a month`() =
        runBlocking {
            restore(Feed(reviews = review(25, "lost", 1500)))
            answer(send = true)
            a.now += LostChanges.WAIT_MS
            a.sync.sync()
            assertNull(a.db.journal().cache(1, LostChanges.KEY))
            assertEquals(mapOf(OutboxGroup.Reviews to 1), GivenUp(a.db.journal()).observe(1).first())
        }

    @Test fun `an unanswered question waits longer than that`() =
        runBlocking {
            restore(Feed(reviews = review(25, "lost", 1500)))
            a.now += 2 * LostChanges.WAIT_MS
            a.sync.sync()
            assertNotNull(question())
        }

    @Test fun `shelves are made before what is in them, and their books follow, also the late ones`() =
        runBlocking {
            fake.json("GET", "/api/v1/works", Json.page(0, 0))
            restore(
                Feed(
                    collections = shelf(4, "Outer", 1500, ordered = true) + "," + shelf(3, "Inner", 1600, parent = 4),
                    members = member(4, 6, 1500, 0) + "," + member(4, 25, 1500, 1) + "," + member(4, 7, 1500, 2),
                ),
            ) { a.db.library().upsertWorks(listOf(work(25))) }
            assertEquals(mapOf(OutboxGroup.Folders to 5), question()!!.counts)
            assertEquals("the shelf is no book", 1, question()!!.waitForBooks)
            answer(send = true)
            var next = 100L
            fake.on("POST", "/api/v1/collections") { r ->
                val name = body(r.body!!.utf8())["name"].toString().trim('"')
                val parent = body(r.body!!.utf8())["parent_id"]?.toString()?.toLong()
                val row = shelf(++next, name, 3100, parent, ordered = name == "Outer")
                FakeServer.jsonResponse(row.replace("{\"id\"", """{"owner":"arthur","mine":true,"id""""), 201)
            }
            fake.json("POST", "/api/v1/collections/101/works", """{"added":1}""")
            fake.json("PUT", "/api/v1/collections/101/order", "{}")
            a.drain()
            assertEquals(
                listOf("POST /collections", "POST /collections", "POST /collections/101/works", "PUT /collections/101/order"),
                sent().map { it.substringBefore(" {") },
            )
            assertEquals("101", body(sent()[1])["parent_id"].toString())
            assertEquals("[6,7]", body(sent()[2])["work_ids"].toString())

            // The last book is found: it goes to the shelf's new id.
            found(31, 72)
            fake.requests.clear()
            a.lost.deliver()
            a.drain()
            assertEquals("POST /collections/101/works {\"work_ids\":[31]}", sent().first())
            assertEquals(null, a.db.journal().cache(1, LostChanges.KEY))
        }

    @Test fun `books of a shelf that is left out are not kept waiting`() =
        runBlocking {
            restore(Feed(collections = shelf(4, "Mine", 1500), members = member(4, 6, 1500) + "," + member(4, 25, 1500)))
            answer(send = false)
            a.drain()
            assertEquals(emptyList<String>(), sent())
            assertNull(a.db.journal().cache(1, LostChanges.KEY))
        }

    // ---- downloads ----

    private suspend fun download(id: Long) {
        val source = folder.newFile("src-$id").apply { writeBytes(ByteArray(2_000) { (it * 7).toByte() }) }
        val files = listOf(ManifestFile(id * 10, "Books/$id.epub", "f$id.epub", source.length(), "x"))
        val manifest = DownloadManifest(id, 25, "epub", files = files)
        assertEquals(AdoptResult.Adopted, a.downloads.adopt(manifest, listOf(source to "f$id.epub"), "New", null, null, null))
    }

    @Test fun `a download leaves an id that may be another book's, with its place and marks`() =
        runBlocking {
            restore(Feed(annotations = highlight("h-1", 60, 1600), progress = place(60, 60.0, 1800))) {
                download(60)
                download(41)
                a.db.downloads().upsert(DownloadEntity(1, 7, 61, 25, "epub", "Half", null, null, DownloadState.QUEUED, 0, 0, 0, null, 0, 0))
            }
            assertNull(a.downloads.row(60))
            assertNull("unfinished: it can be asked for again", a.downloads.row(61))
            assertNotNull("known to the copy", a.downloads.row(41))
            val book = a.phone.all().single()
            assertEquals("it came from here, but from no item one can ask for", -60L, book.originItemId)
            assertEquals(0L, book.linkedItemId)
            assertNull("its marks went along", question())
            assertEquals(
                1,
                personal
                    .annotations(
                        0,
                        app.moreader.data.phone.PhoneIds
                            .itemId(book.id),
                    ).size,
            )
            assertFalse(File(a.filesDir, "downloads/1/7/60").exists())
        }

    @Test fun `a comic is known again by its name`() =
        runBlocking {
            found(31, 72, kind = "comic")
            restore(Feed()) {
                a.db.library().upsertWorks(listOf(work(25)))
                a.db.library().upsertItems(listOf(item(60, 25, "comic")))
                val pages = listOf(PageInfoDto(0, "0.jpg"))
                val source = folder.newFile("page").apply { writeBytes(ByteArray(2_000)) }
                val manifest = DownloadManifest(60, 25, "comic", pages = pages)
                assertEquals(AdoptResult.Adopted, a.downloads.adopt(manifest, listOf(source to "p0"), "New", null, null, null))
            }
            assertNull(question())
            assertEquals(
                "the item it can be linked to",
                72L,
                a.phone
                    .all()
                    .single()
                    .originItemId,
            )
            assertNull(a.db.journal().cache(1, LostChanges.KEY))
        }

    @Test fun `not under an open book`() =
        runBlocking {
            lateinit var close: () -> Unit
            restore(Feed(reviews = review(6, "lost", 1500))) {
                download(60)
                close = a.openBooks.hold(60)
            }
            assertEquals("the restore is still to be dealt with", 2000L, personal.syncState(1, 7)!!.changesSince)
            assertNotNull(a.downloads.row(60))
            assertNull(question())
            close()
            a.sync.sync()
            assertEquals(3000L, personal.syncState(1, 7)!!.changesSince)
            assertNull(a.downloads.row(60))
            assertNotNull(question())
        }

    // ---- a lot of it ----

    @Test fun `thousands of highlights fit in what Android can read`() =
        runBlocking {
            val many = (1..6_000).joinToString(
                ",",
            ) { highlight("00000000-0000-4000-8000-%012d".format(it), 12, 1600, "Note $it. ".repeat(40)) }
            restore(Feed(annotations = many))
            assertEquals(mapOf(OutboxGroup.Marks to 6_000), question()!!.counts)
            assertTrue(
                a.db
                    .journal()
                    .cache(1, LostChanges.KEY)!!
                    .json.length < 1_000_000,
            )
        }

    // ---- again ----

    @Test fun `a second restore does not lose what the first one set aside`() =
        runBlocking {
            restore(Feed(reviews = review(6, "first", 1500)))
            // It synced with the restored server, which is then restored once more.
            personal.upsertSyncState(personal.syncState(1, 7)!!.copy(changesSince = 2000))
            personal.upsertReview(personal.reviewOf(7, "second", 2500))
            a.sync.sync()
            answer(send = true)
            answer(send = true)
            assertNull(question())
            a.drain()
            assertEquals(setOf("\"first\"", "\"second\""), sent().map { body(it)["body"].toString() }.toSet())
        }

    private fun app.moreader.data.db.PersonalDao.reviewOf(
        work: Long,
        body: String,
        at: Long,
    ) = app.moreader.data.db
        .ReviewEntity(1, work, 8, body, true, at, at, deleted = false)
}
