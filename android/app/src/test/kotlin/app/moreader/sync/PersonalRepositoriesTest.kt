package app.moreader.sync

import app.moreader.data.api.PutProgressRequestDto
import app.moreader.data.api.PutProgressResult
import app.moreader.data.model.ReadStatus
import app.moreader.data.sync.FolderException
import app.moreader.data.sync.OutboxKinds
import app.moreader.support.AccountFixture
import app.moreader.support.FakeServer
import app.moreader.support.expectThrows
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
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

/** What the screens do offline: they write Room and queue; reading Room shows the change at once. */
@RunWith(RobolectricTestRunner::class)
class PersonalRepositoriesTest {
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

    private fun kinds() = a.db
        .outbox()
        .let { runBlocking { it.all(1, 7) } }
        .map { it.kind }

    // ---- reads and reviews ----

    @Test fun `moving through want, reading and finished keeps one open read, then a new read starts the next time`() =
        runBlocking {
            a.shelf.setStatus(3, ReadStatus.Want, today = "2026-12-01")
            a.shelf.setStatus(3, ReadStatus.Reading, today = "2026-12-02")
            a.shelf.setStatus(3, ReadStatus.Finished, today = "2026-12-20")
            val reads = a.shelf.observeReads(3).first()
            assertEquals(1, reads.size)
            assertEquals(ReadStatus.Finished, reads.single().status)
            assertEquals("2026-12-02", reads.single().startedOn)
            assertEquals("2026-12-20", reads.single().finishedOn)
            assertEquals(listOf(OutboxKinds.READ_CREATE, OutboxKinds.READ_UPDATE, OutboxKinds.READ_UPDATE), kinds())

            a.seconds += 3600
            a.shelf.setStatus(3, ReadStatus.Reading, today = "2027-01-05") // a re-read, an hour later
            val after = a.shelf.observeReads(3).first()
            assertEquals(2, after.size)
            assertEquals(ReadStatus.Reading, after.first().status)
            assertEquals("a finished read is never reopened", ReadStatus.Finished, after.last().status)
        }

    @Test fun `setting the status it already has queues nothing`() =
        runBlocking {
            a.shelf.setStatus(3, ReadStatus.Want, today = "2026-12-01")
            val before = a.db.outbox().countAll()
            a.shelf.setStatus(3, ReadStatus.Want, today = "2026-12-01")
            assertEquals(before, a.db.outbox().countAll())
        }

    @Test fun `a rating keeps the text, a review with neither rating nor text is deleted, a bad rating is refused`() =
        runBlocking {
            a.shelf.saveReview(3, 6, "Fine", true)
            a.shelf.setRating(3, 9)
            val review = a.shelf.observeReview(3).first()!!
            assertEquals(9, review.ratingHalfStars)
            assertEquals("Fine", review.body)
            assertTrue(review.isPrivate)
            expectThrows<IllegalArgumentException> { a.shelf.setRating(3, 11) }
            a.shelf.saveReview(3, null, "  ", true)
            assertNull(a.shelf.observeReview(3).first())
            assertEquals(listOf(OutboxKinds.REVIEW_DELETE), kinds())
        }

    // ---- hiding ----

    @Test fun `hiding and unhiding are instant and one row says the last word`() =
        runBlocking {
            a.hidden.hide(5)
            assertEquals(setOf(5L), a.hidden.observeHiddenIds().first())
            a.hidden.hide(5) // already
            a.hidden.unhide(5)
            assertEquals(emptySet<Long>(), a.hidden.observeHiddenIds().first())
            assertEquals(listOf(OutboxKinds.HIDDEN_REMOVE), kinds())
        }

    // ---- folders ----

    @Test fun `folders nest, refuse cycles and too much depth, and deleting one takes what is under it`() =
        runBlocking {
            val top = a.folders.create("Top", null)
            val mid = a.folders.create("Mid", top)
            val leaf = a.folders.create("Leaf", mid)
            a.folders.addWorks(leaf, listOf(1, 2))

            expectThrows<FolderException> { a.folders.move(top, leaf) } // into its own subfolder
            expectThrows<FolderException> { a.folders.move(top, top) }
            expectThrows<FolderException> { a.folders.create(" ", null) }

            var parent = leaf
            repeat(5) { parent = a.folders.create("L$it", parent) } // depth 8
            expectThrows<FolderException> { a.folders.create("too deep", parent) }

            a.folders.move(leaf, null)
            assertEquals(
                null,
                a.folders
                    .observeFolders()
                    .first()
                    .first { it.id == leaf }
                    .parentId,
            )

            a.folders.delete(top)
            val left = a.folders
                .observeFolders()
                .first()
                .map { it.name }
            assertFalse("Top" in left || "Mid" in left)
            assertTrue("Leaf was moved out before, it stays", "Leaf" in left)
        }

    @Test fun `works go in and out of a folder, a reading list can be reordered, a plain folder cannot`() =
        runBlocking {
            val list = a.folders.create("Reading order", null, ordered = true)
            val plain = a.folders.create("Plain", null)
            a.folders.addWorks(list, listOf(10, 11, 12))
            a.folders.addWorks(list, listOf(11)) // already in: nothing new
            assertEquals(listOf(10L, 11L, 12L), a.folders.observeWorkIds(list).first())

            a.folders.reorder(list, listOf(12, 10, 11))
            assertEquals(listOf(12L, 10L, 11L), a.folders.observeWorkIds(list).first())
            a.folders.removeWork(list, 10)
            assertEquals(listOf(12L, 11L), a.folders.observeWorkIds(list).first())
            assertEquals(setOf(list), a.folders.observeFoldersOf(11).first())
            expectThrows<FolderException> { a.folders.reorder(plain, listOf(1)) }
            Unit
        }

    @Test fun `the works of a folder show from the library cache in the folder's order`() =
        runBlocking {
            val id = a.folders.create("Mine", null)
            a.folders.addWorks(id, listOf(2, 1))
            a.db.library().upsertWorks(
                listOf(1L, 2L).map {
                    app.moreader.data.db.WorkEntity(
                        1,
                        it,
                        "Work $it",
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
                        "w$it",
                        "w$it",
                        1,
                    )
                },
            )
            assertEquals(
                listOf("Work 2", "Work 1"),
                a.folders
                    .observeWorks(id)
                    .first()
                    .map { it.title },
            )
        }

    // ---- bookmarks ----

    @Test fun `a bookmark is added, found and removed with the same call`() =
        runBlocking {
            assertTrue(a.bookmarks.toggle(30, 7, 120))
            assertTrue(a.bookmarks.toggle(30, 3, 120))
            assertEquals(
                listOf(3, 7),
                a.bookmarks
                    .observe(30)
                    .first()
                    .map { it.page },
            )
            assertFalse(a.bookmarks.toggle(30, 7, 120))
            assertEquals(
                listOf(3),
                a.bookmarks
                    .observe(30)
                    .first()
                    .map { it.page },
            )
            assertEquals(listOf(OutboxKinds.BOOKMARK_CREATE, OutboxKinds.BOOKMARK_CREATE, OutboxKinds.BOOKMARK_DELETE), kinds())
        }

    // ---- positions ----

    @Test fun `a position is saved at once to Room and sent to the server when it can be reached`() =
        runBlocking {
            fake.json(
                "PUT",
                "/api/v1/items/9/progress",
                """{"item_id":9,"locator":{"page":4},"percent":20.0,"updated_at":100,"changed_at":101}""",
            )
            val result = a.progress.put(9, PutProgressRequestDto(JsonObject(mapOf("page" to JsonPrimitive(4))), 20.0, 100))
            assertTrue(result is PutProgressResult.Saved)
            assertEquals(
                101L,
                a.db
                    .personal()
                    .progress(1, 9)!!
                    .changedAt,
            )
            assertEquals("nothing is left to send", 0, a.db.outbox().countAll())
        }

    @Test fun `a refused position is not queued, an unreachable server queues it, and offline the saved position is the local one`() =
        runBlocking {
            fake.json("PUT", "/api/v1/items/9/progress", """{"error":"invalid_request","message":"no"}""", 400)
            expectThrows<app.moreader.data.api.ApiException> {
                a.progress.put(9, PutProgressRequestDto(JsonObject(emptyMap()), 1.0, 1))
            }
            assertEquals(0, a.db.outbox().countAll())

            fake.json("PUT", "/api/v1/items/9/progress", """{"error":"x","message":"x"}""", 502)
            a.progress.put(9, PutProgressRequestDto(JsonObject(mapOf("page" to JsonPrimitive(8))), 40.0, 200))
            assertEquals(1, a.db.outbox().countAll())
            assertTrue("the runner was woken", a.kicks.isNotEmpty())

            fake.stop()
            val saved = a.progress.get(9)
            assertNotNull(saved)
            assertEquals(40.0, saved!!.percent, 0.0)
        }

    @Test fun `a 409 keeps the server's row and reports it`() =
        runBlocking {
            val current = """{"item_id":9,"locator":{"page":30},"percent":90.0,"updated_at":900,"changed_at":901,"device_id":2}"""
            fake.on("PUT", "/api/v1/items/9/progress") {
                FakeServer.jsonResponse("""{"error":"stale_progress","message":"newer","current":$current}""", 409)
            }
            val result = a.progress.put(9, PutProgressRequestDto(JsonObject(emptyMap()), 10.0, 100))
            assertTrue(result is PutProgressResult.Stale)
            assertEquals(
                90.0,
                a.db
                    .personal()
                    .progress(1, 9)!!
                    .percent,
                0.0,
            )
            assertEquals(0, a.db.outbox().countAll())
        }
}
