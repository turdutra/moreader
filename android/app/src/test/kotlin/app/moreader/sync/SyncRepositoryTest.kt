package app.moreader.sync

import app.moreader.data.api.ApiJson
import app.moreader.data.sync.SyncResult
import app.moreader.support.AccountFixture
import app.moreader.support.FakeServer
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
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

/** The pull side of ADR 0015: cursors, upserts, tombstones, last write wins, and the server's `resync`. */
@RunWith(RobolectricTestRunner::class)
class SyncRepositoryTest {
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

    private fun changes(
        time: Long,
        reviews: String = "",
        reads: String = "",
        collections: String = "",
        collectionWorks: String = "",
        hidden: String = "",
        annotations: String = "",
        resync: Boolean? = null,
    ) = """{"server_time":$time,"reviews":[$reviews],"reads":[$reads],"collections":[$collections],""" +
        """"collection_works":[$collectionWorks],"hidden_works":[$hidden],"annotations":[$annotations]""" +
        (if (resync != null) ""","resync":$resync""" else "") + "}"

    private fun progress(
        time: Long,
        vararg rows: String,
    ) = """{"server_time":$time,"progress":[${rows.joinToString(",")}]}"""

    private fun progressRow(
        item: Long,
        percent: Double,
        updatedAt: Long,
    ) = """{"item_id":$item,"locator":{"page":3},"percent":$percent,"updated_at":$updatedAt,"changed_at":$updatedAt}"""

    private fun review(
        work: Long,
        stars: Int,
        updatedAt: Long,
        deleted: Boolean = false,
    ) = """{"work_id":$work,"body":"b","private":false,"rating_half_stars":$stars,"created_at":1,""" +
        """"updated_at":$updatedAt,"deleted":$deleted}"""

    @Test fun `a first sync applies every kind of row and stores both cursors`() =
        runBlocking {
            fake.json(
                "GET",
                "/api/v1/me/changes",
                changes(
                    time = 1000,
                    reviews = review(5, 8, 10),
                    reads = """{"id":3,"work_id":5,"status":"finished","finished_on":"2026-01-02","created_at":1,""" +
                        """"updated_at":10,"deleted":false}""",
                    collections = """{"id":9,"name":"Epics","kind":"folder","ordered":true,"visibility":"private",""" +
                        """"position":0,"created_at":1,"updated_at":10,"deleted":false}""",
                    collectionWorks = """{"collection_id":9,"work_id":5,"position":0,"added_at":1,"updated_at":10,"deleted":false}""",
                    hidden = """{"work_id":6,"created_at":1,"updated_at":10,"deleted":false}""",
                    annotations = """{"id":"u-1","item_id":12,"kind":"bookmark","locator":{"type":"comic","page":4,""" +
                        """"pages":30},"page":4,"created_at":1,"updated_at":10,"deleted":false}""",
                ),
            )
            fake.json("GET", "/api/v1/progress", progress(1001, progressRow(12, 40.0, 10)))

            val result = a.sync.sync() as SyncResult.Done

            assertEquals(7, result.rows)
            assertFalse(result.resynced)
            assertEquals(1, a.flushes)
            val p = a.db.personal()
            assertEquals(
                8,
                a.shelf
                    .observeReview(5)
                    .first()!!
                    .ratingHalfStars,
            )
            assertEquals(
                "finished",
                a.shelf
                    .observeReads(5)
                    .first()
                    .single()
                    .status.wire,
            )
            assertEquals("Epics", p.collection(1, 9)!!.name)
            assertEquals(listOf(5L), p.collectionWorks(1, 9).map { it.workId })
            assertEquals(setOf(6L), a.hidden.hiddenIds())
            assertEquals(4, p.bookmarks(1, 12).single().page)
            assertEquals(40.0, p.progress(1, 12)!!.percent, 0.0)
            val state = p.syncState(1, 7)!!
            assertEquals(1000L, state.changesSince)
            assertEquals(1001L, state.progressSince)
            // the next pull starts at the cursor
            fake.requests.clear()
            fake.json("GET", "/api/v1/me/changes", changes(2000))
            fake.json("GET", "/api/v1/progress", progress(2001))
            a.sync.sync()
            assertEquals(
                "1000",
                fake.requests
                    .first { it.url.encodedPath == "/api/v1/me/changes" }
                    .url
                    .queryParameter("since"),
            )
            assertEquals(
                "1001",
                fake.requests
                    .first { it.url.encodedPath == "/api/v1/progress" }
                    .url
                    .queryParameter("since"),
            )
        }

    @Test fun `a tombstone removes a row, and an older server row does not undo a newer local change`() =
        runBlocking {
            fake.json(
                "GET",
                "/api/v1/me/changes",
                changes(10, reviews = review(5, 8, 10), hidden = """{"work_id":6,"created_at":1,"updated_at":10,"deleted":false}"""),
            )
            fake.json("GET", "/api/v1/progress", progress(10))
            a.sync.sync()
            assertEquals(setOf(6L), a.hidden.hiddenIds())

            fake.json(
                "GET",
                "/api/v1/me/changes",
                changes(
                    20,
                    reviews = review(5, 0, 12, deleted = true),
                    hidden = """{"work_id":6,"created_at":1,"updated_at":12,"deleted":true}""",
                ),
            )
            a.sync.sync()
            assertNull("the review is a tombstone", a.shelf.observeReview(5).first())
            assertEquals(emptySet<Long>(), a.hidden.hiddenIds())

            // the user edits the review on this phone (updated_at = now); a late server row from before does not win
            a.seconds = 100
            a.shelf.saveReview(5, 3, "mine")
            fake.json("GET", "/api/v1/me/changes", changes(30, reviews = review(5, 9, 50)))
            a.sync.sync()
            assertEquals(
                3,
                a.shelf
                    .observeReview(5)
                    .first()!!
                    .ratingHalfStars,
            )
            // a server row that is newer wins
            fake.json("GET", "/api/v1/me/changes", changes(40, reviews = review(5, 9, 150)))
            a.sync.sync()
            assertEquals(
                9,
                a.shelf
                    .observeReview(5)
                    .first()!!
                    .ratingHalfStars,
            )
        }

    @Test fun `the resync of the first start after an update keeps everything that waits to be sent`() =
        runBlocking {
            // As v0.1.6 left it, offline: a position and a review queued, no base; the migration reset the cursor.
            fake.json("PUT", "/api/v1/items/12/progress", """{"error":"offline","message":"x"}""", 503)
            fake.json("PUT", "/api/v1/works/3/review", """{"error":"offline","message":"x"}""", 503)
            val locator = kotlinx.serialization.json.JsonObject(emptyMap())
            a.progress.put(
                12,
                app.moreader.data.api
                    .PutProgressRequestDto(locator, 80.0, 500),
            )
            a.shelf.saveReview(3, 8, "Good")
            a.db.journal().upsertCache(
                app.moreader.data.db
                    .JournalCacheEntity(1, "base:12", "{}", 1),
            )
            a.db.personal().upsertSyncState(
                app.moreader.data.db
                    .SyncStateEntity(1, 7, 0, 90, 0),
            )
            var asked = 0
            fake.on("GET", "/api/v1/me/changes") { FakeServer.jsonResponse(changes(10, resync = asked++ == 0)) }
            fake.json("GET", "/api/v1/progress", progress(10, progressRow(12, 20.0, 400)))

            val result = a.sync.sync()

            assertTrue("$result", (result as SyncResult.Done).resynced)
            assertEquals(
                listOf("progress_put", "review_put"),
                a.db
                    .outbox()
                    .all(1, 7)
                    .map { it.kind }
                    .sorted(),
            )
            assertEquals(
                80.0,
                a.db
                    .personal()
                    .progress(1, 12)!!
                    .percent,
                0.0,
            )
            assertNotNull(a.db.journal().cache(1, "base:12"))
        }

    @Test fun `a progress row does not replace a position that waits to be sent, and replaces one that was`() =
        runBlocking {
            fake.json("PUT", "/api/v1/items/12/progress", """{"error":"offline","message":"x"}""", 503)
            a.progress.put(
                12,
                app.moreader.data.api
                    .PutProgressRequestDto(kotlinx.serialization.json.JsonObject(emptyMap()), 55.0, 500),
            )
            fake.json("GET", "/api/v1/me/changes", changes(10))
            fake.json("GET", "/api/v1/progress", progress(10, progressRow(12, 20.0, 400)))
            // the outbox goes first: the position is still refused (503), the pull follows
            a.sync.sync()
            assertEquals(
                55.0,
                a.db
                    .personal()
                    .progress(1, 12)!!
                    .percent,
                0.0,
            )
            // Newer, but ours is still waiting: the user is asked at the next opening, not overruled here.
            fake.json("GET", "/api/v1/progress", progress(20, progressRow(12, 70.0, 600)))
            a.sync.sync()
            assertEquals(
                55.0,
                a.db
                    .personal()
                    .progress(1, 12)!!
                    .percent,
                0.0,
            )
            a.db.outbox().deleteAll()
            a.sync.sync()
            assertEquals(
                70.0,
                a.db
                    .personal()
                    .progress(1, 12)!!
                    .percent,
                0.0,
            )
        }

    @Test fun `resync drops what was cached from the server, fetches it all again and checks the downloads`() =
        runBlocking {
            // state before: a cached work, a folder, a hidden mark, a position and a cursor
            fake.json(
                "GET",
                "/api/v1/me/changes",
                changes(
                    100,
                    hidden = """{"work_id":6,"created_at":1,"updated_at":10,"deleted":false}""",
                    collections = """{"id":9,"name":"Old","kind":"folder","ordered":false,"visibility":"private",""" +
                        """"position":0,"created_at":1,"updated_at":10,"deleted":false}""",
                ),
            )
            fake.json("GET", "/api/v1/progress", progress(100, progressRow(12, 40.0, 10)))
            a.sync.sync()
            a.db.library().upsertWorks(listOf(workEntity(77)))
            assertEquals(
                100L,
                a.db
                    .personal()
                    .syncState(1, 7)!!
                    .changesSince,
            )
            a.outbox.enqueue(1, 7, "hidden_add", """{"work_id":1}""") // a change that waits stays
            fake.json("POST", "/api/v1/me/hidden", """{"error":"busy","message":"later"}""", 503)

            fake.requests.clear()
            val calls = java.util.concurrent.atomic
                .AtomicInteger()
            fake.on("GET", "/api/v1/me/changes") { r ->
                // the first answer (cursor 100) says resync; the fetch from zero comes back with what the user may see now
                if (calls.getAndIncrement() == 0) {
                    FakeServer.jsonResponse(changes(200, resync = true))
                } else {
                    assertEquals("0", r.url.queryParameter("since"))
                    FakeServer.jsonResponse(
                        changes(
                            300,
                            collections = """{"id":10,"name":"Allowed","kind":"folder","ordered":false,""" +
                                """"visibility":"private","position":0,"created_at":1,"updated_at":10,"deleted":false}""",
                            resync = true,
                        ),
                    )
                }
            }
            fake.json("GET", "/api/v1/progress", progress(300))

            val result = a.sync.sync() as SyncResult.Done

            assertTrue(result.resynced)
            assertEquals("a resync on the second answer is not asked for again", 2, calls.get())
            assertEquals(1, a.afterResync)
            val p = a.db.personal()
            assertNull("the old folder is gone", p.collection(1, 9))
            assertNotNull(p.collection(1, 10))
            assertEquals(emptySet<Long>(), a.hidden.hiddenIds())
            assertNull(p.progress(1, 12))
            assertEquals(
                0,
                a.db
                    .library()
                    .rawWorks(
                        app.moreader.data.repo.WorkQueries
                            .all(1, null),
                    ).size,
            )
            assertEquals(300L, p.syncState(1, 7)!!.changesSince)
            assertEquals(
                "the progress feed was asked from zero",
                "0",
                fake.requests
                    .last {
                        it.url.encodedPath == "/api/v1/progress"
                    }.url
                    .queryParameter("since"),
            )
            assertEquals(
                "the waiting change is still there",
                1,
                a.db
                    .outbox()
                    .all(1, 7)
                    .size,
            )
        }

    @Test fun `a server that does not send resync never triggers it`() =
        runBlocking {
            val dto = ApiJson.decodeFromString(
                app.moreader.data.api.ChangesInfoDto
                    .serializer(),
                changes(5),
            )
            assertFalse(dto.resync)
            fake.json("GET", "/api/v1/me/changes", changes(5))
            fake.json("GET", "/api/v1/progress", progress(5))
            assertEquals(0, (a.sync.sync() as SyncResult.Done).let { if (it.resynced) 1 else 0 })
            assertEquals(0, a.afterResync)
        }

    @Test fun `no network is a result, not a crash, and a refused token tells the session manager`() =
        runBlocking {
            fake.stop()
            assertEquals(SyncResult.Offline, a.sync.sync())
            // a fresh server on a new port: use a fresh fixture pointing at it
            val other = FakeServer().start()
            val b = AccountFixture(other, folder.newFolder("files2"))
            other.json("GET", "/api/v1/me/changes", """{"error":"unauthorized","message":"no"}""", 401)
            assertTrue(b.sync.sync() is SyncResult.Failed)
            assertEquals(1, b.unauthorized)
            b.close()
            other.stop()
        }

    @Test fun `tombstones older than the margin are purged, newer ones stay`() =
        runBlocking {
            a.now = 100L * 24 * 3600 * 1000
            fake.json(
                "GET",
                "/api/v1/me/changes",
                changes(
                    1,
                    hidden = """{"work_id":6,"created_at":1,"updated_at":10,"deleted":true},{"work_id":7,"created_at":1,""" +
                        """"updated_at":${a.now / 1000},"deleted":true}""",
                ),
            )
            fake.json("GET", "/api/v1/progress", progress(1))
            a.sync.sync()
            assertNull(a.db.personal().hidden(1, 6))
            assertNotNull(a.db.personal().hidden(1, 7))
        }

    @Test fun `a deletion the server has not taken is not forgotten, however old`() =
        runBlocking {
            a.now = 100L * 24 * 3600 * 1000
            a.seconds = 10
            a.hidden.hide(6)
            a.hidden.unhide(6)
            fake.json("DELETE", "/api/v1/me/hidden/6", """{"error":"internal","message":"x"}""", 500)
            fake.json("GET", "/api/v1/me/changes", changes(1))
            fake.json("GET", "/api/v1/progress", progress(1))
            a.sync.sync()
            assertNotNull(a.db.personal().hidden(1, 6))

            fake.json("DELETE", "/api/v1/me/hidden/6", "{}")
            a.sync.sync()
            a.sync.sync()
            assertNull(a.db.personal().hidden(1, 6))
        }

    private fun workEntity(id: Long) =
        app.moreader.data.db.WorkEntity(
            1,
            id,
            "W$id",
            null,
            "[]",
            null,
            ",epub,",
            false,
            null,
            null,
            null,
            null,
            null,
            "w$id",
            "w$id",
            1,
        )

    @Test fun `a server that goes away in the middle of a resync leaves the phone what it had`() =
        runBlocking {
            fake.json("GET", "/api/v1/me/changes", changes(100, reviews = review(5, 8, 10)))
            fake.json("GET", "/api/v1/progress", progress(100, progressRow(12, 40.0, 10)))
            a.sync.sync()
            // Everything is to be fetched again, and the places do not come.
            fake.json("GET", "/api/v1/me/changes", changes(200, resync = true))
            fake.json("GET", "/api/v1/progress", """{"error":"busy","message":"later"}""", 503)
            a.sync.sync()
            val p = a.db.personal()
            assertEquals("else the book would open at its beginning", 40.0, p.progress(1, 12)!!.percent, 0.0)
            assertEquals(100L, p.syncState(1, 7)!!.changesSince)

            fake.json("GET", "/api/v1/progress", progress(200, progressRow(12, 50.0, 20)))
            assertTrue((a.sync.sync() as SyncResult.Done).resynced)
            assertEquals(50.0, p.progress(1, 12)!!.percent, 0.0)
            assertEquals(200L, p.syncState(1, 7)!!.changesSince)
        }
}
