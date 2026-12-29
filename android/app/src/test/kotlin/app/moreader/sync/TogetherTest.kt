package app.moreader.sync

import androidx.lifecycle.viewModelScope
import app.moreader.R
import app.moreader.data.api.PutProgressRequestDto
import app.moreader.data.db.CollectionEntity
import app.moreader.data.db.ProgressEntity
import app.moreader.data.model.ReadStatus
import app.moreader.data.outbox.Outbox
import app.moreader.data.sync.FolderException
import app.moreader.data.sync.OutboxKinds
import app.moreader.data.sync.SyncRepository
import app.moreader.data.sync.SyncResult
import app.moreader.support.AccountFixture
import app.moreader.support.FakeServer
import app.moreader.support.PlainTestApplication
import app.moreader.support.expectThrows
import app.moreader.ui.folders.FolderViewModel
import app.moreader.ui.folders.movableTargets
import app.moreader.ui.folders.treeOf
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.job
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.setMain
import kotlinx.coroutines.withTimeout
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/**
 * A change made here is on the phone and on its way to the server, or neither; and no answer of the server that was
 * asked for before it takes its place.
 */
@OptIn(ExperimentalCoroutinesApi::class)
@Config(application = PlainTestApplication::class)
@RunWith(RobolectricTestRunner::class)
class TogetherTest {
    @get:Rule val folder = TemporaryFolder()
    private val fake = FakeServer()
    private lateinit var a: AccountFixture
    private val models = mutableListOf<FolderViewModel>()

    @Before fun setUp() {
        Dispatchers.setMain(Dispatchers.Unconfined)
        fake.start()
        a = AccountFixture(fake, folder.newFolder("files"))
    }

    private fun folderModel(id: Long) = FolderViewModel(a.folders, id, null).also { models += it }

    /** A view model still collecting when Main is reset fails whichever test runs next: stop them first. */
    @After fun tearDown() {
        runBlocking {
            models.forEach {
                it.viewModelScope.coroutineContext.job
                    .cancelAndJoin()
            }
        }
        Dispatchers.resetMain()
        a.close()
        fake.stop()
    }

    private suspend fun outbox() = a.db.outbox().all(1, 7)

    @Test fun `a change that cannot be queued is not on the phone either`() =
        runBlocking {
            a.shelf.saveReview(3, 8, "before")
            a.db.openHelper.writableDatabase
                .execSQL("DROP TABLE outbox")

            expectThrows<Exception> { a.shelf.saveReview(3, 2, "after") }
            expectThrows<Exception> { a.shelf.setStatus(3, ReadStatus.Finished) }
            expectThrows<Exception> { a.hidden.hide(3) }
            expectThrows<Exception> { a.bookmarks.toggle(9, 4, 10) }
            expectThrows<Exception> { a.annotations.bookmark(9, JsonObject(emptyMap())) }
            expectThrows<Exception> { a.folders.create("Folder", null) }
            expectThrows<Exception> { a.progress.put(9, position(3, at = 1_000)) }

            val personal = a.db.personal()
            assertEquals("before", personal.review(1, 3)!!.body)
            assertEquals(emptyList<Any>(), personal.readsOf(1, 3))
            assertNull(personal.hidden(1, 3))
            assertEquals(emptyList<Any>(), personal.annotations(1, 9))
            assertEquals(emptyList<Any>(), personal.collections(1))
            assertNull(personal.progress(1, 9))
        }

    @Test fun `the older one still waits when a newer one cannot take its place`() =
        runBlocking {
            val outbox = Outbox(a.db.outbox())
            outbox.enqueue(1, 7, "review_put", "old", "review:3")
            a.db.openHelper.writableDatabase
                .execSQL("CREATE TRIGGER full BEFORE INSERT ON outbox BEGIN SELECT RAISE(ABORT, 'full'); END")
            expectThrows<Exception> { outbox.enqueue(1, 7, "review_put", "new", "review:3") }
            assertEquals(listOf("old"), outbox().map { it.payloadJson })
        }

    @Test fun `a library unticked while the settings screen asks stays unticked`() =
        runBlocking {
            fake.json("GET", "/api/v1/libraries/summary", """[{"id":1,"name":"Books","work_count":0,"hidden":false}]""")
            fake.json("PUT", "/api/v1/me/libraries", """{"hidden_library_ids":[1]}""")
            var reaches = false
            fake.on("GET", "/api/v1/me/libraries") {
                // The tap comes after the server has read its own list; the second time it has even been sent by then.
                runBlocking {
                    a.libraries.setShown(1, false)
                    if (reaches) a.drain()
                }
                FakeServer.jsonResponse("""{"hidden_library_ids":[]}""")
            }
            a.libraries.refresh()
            assertEquals(listOf(1L), a.db.visibility().hiddenLibraries(1))

            a.db.outbox().deleteAll()
            a.db.visibility().replaceHiddenLibraries(1, emptyList())
            reaches = true
            a.libraries.refresh()
            assertEquals(listOf(1L), a.db.visibility().hiddenLibraries(1))
        }

    // ---- positions ----

    private fun position(
        page: Int,
        at: Long,
    ) = PutProgressRequestDto(JsonObject(mapOf("page" to JsonPrimitive(page))), page.toDouble(), at)

    private fun row(
        page: Int,
        at: Long,
        device: Long = 8,
    ) = """{"item_id":9,"locator":{"page":$page},"percent":$page.0,"updated_at":$at,"changed_at":$at,"device_id":$device}"""

    private fun thisDevice() =
        fake.json("GET", "/api/v1/auth/devices", """[{"id":8,"name":"Phone","created_at":1,"last_seen":2,"current":true}]""")

    /** The server's rule: a position older than the one it has is refused. */
    private fun keepsTheNewer(first: String) {
        var stored = first
        fake.on("GET", "/api/v1/items/9/progress") { FakeServer.jsonResponse(stored) }
        fake.on("PUT", "/api/v1/items/9/progress") { request ->
            val body = request.body!!.utf8()

            fun at(json: String) = Regex("\"updated_at\":(\\d+)").find(json)!!.groupValues[1].toLong()
            if (at(body) < at(stored)) {
                FakeServer.jsonResponse("""{"error":"stale_progress","message":"newer","current":$stored}""", 409)
            } else {
                stored = """{"item_id":9,""" + body.drop(1).dropLast(1) + ""","changed_at":1,"device_id":8}"""
                FakeServer.jsonResponse(stored)
            }
        }
    }

    @Test fun `the outbox does not take this phone's latest place for old news`() =
        runBlocking {
            thisDevice()
            keepsTheNewer(row(10, at = 5_000))
            val op =
                app.moreader.data.sync
                    .ProgressPutOp(9, JsonObject(mapOf("page" to JsonPrimitive(14))), 14.0, 1_400, null)
            a.db.personal().upsertProgress(ProgressEntity(1, 9, """{"page":14}""", 14.0, null, 1_400, 0, null))
            a.writer.queue(
                OutboxKinds.PROGRESS_PUT,
                app.moreader.data.sync.ProgressPutOp
                    .serializer(),
                op,
                dedupeKey = "progress:9",
            )

            a.drain()

            assertEquals(emptyList<Any>(), outbox())
            assertEquals("the server has it", 14.0, a.api.progress(9)!!.percent, 0.0)
            assertEquals("and so has the phone", 14.0, a.progress.local(9)!!.percent, 0.0)
        }

    @Test fun `the answer to one place does not replace the next, turned to in the same second`() =
        runBlocking {
            thisDevice()
            fake.json("GET", "/api/v1/items/9/progress", "null")
            var first = true
            fake.on("PUT", "/api/v1/items/9/progress") { request ->
                // The next page is turned while the first is on its way.
                if (first) {
                    first = false
                    runBlocking { a.progress.keep(9, position(4, at = 1_000)) }
                }
                FakeServer.jsonResponse(
                    """{"item_id":9,""" + request.body!!
                        .utf8()
                        .drop(1)
                        .dropLast(1) + ""","changed_at":1,"device_id":8}""",
                )
            }

            a.progress.keep(9, position(3, at = 1_000))

            assertEquals(4.0, a.progress.local(9)!!.percent, 0.0)
            assertTrue("it is still to be sent", a.progress.unsent(9))
            a.progress.settle(9)
            assertEquals(4.0, a.progress.local(9)!!.percent, 0.0)
            assertFalse(a.progress.unsent(9))
        }

    @Test fun `an answer that comes after the sign-out is not stored`() =
        runBlocking {
            var signedIn = true
            fake.on("GET", "/api/v1/me/changes") {
                signedIn = false
                FakeServer.jsonResponse(
                    """{"server_time":5,"reviews":[{"work_id":3,"body":"secret","private":true,"created_at":1,"updated_at":2,""" +
                        """"deleted":false}],"reads":[],"collections":[],"collection_works":[],"hidden_works":[],"annotations":[]}""",
                )
            }
            fake.json("GET", "/api/v1/progress", """{"server_time":5,"progress":[]}""")
            val sync = SyncRepository(a.api, a.db, 1, 7, current = { signedIn })

            assertTrue(sync.sync() is SyncResult.Failed)

            assertNull(a.db.personal().review(1, 3))
            assertNull(a.db.personal().syncState(1, 7))
        }

    // ---- folders ----

    private fun server(id: Long) =
        fake.json(
            "POST",
            "/api/v1/collections",
            """{"id":$id,"name":"New","kind":"folder","ordered":true,"visibility":"private","position":0,"owner":"arthur","mine":true,""" +
                """"created_at":5,"updated_at":6}""",
            201,
        )

    @Test fun `a folder opened as soon as it is made stays open, and changes, when the server gives it its id`() =
        runBlocking {
            val made = a.folders.create("New", null, ordered = true)
            a.folders.addWorks(made, listOf(11, 12))
            val vm = folderModel(made)
            val watching = launch(Dispatchers.Default) { vm.state.collect {} }
            withTimeout(10_000) { vm.state.first { it.unknownWorks == 2 } }
            server(100)
            fake.json("POST", "/api/v1/collections/100/works", """{"added":2}""")
            a.drain()

            withTimeout(10_000) { vm.state.first { it.folder?.id == 100L && it.unknownWorks == 2 } }
            vm.remove(11)
            withTimeout(10_000) { vm.state.first { it.unknownWorks == 1 } }
            assertEquals(listOf(OutboxKinds.COLLECTION_WORKS_REMOVE), outbox().map { it.kind })
            assertTrue(""""collection_id":100""" in outbox().single().payloadJson)
            watching.cancel()
        }

    @Test fun `a change of a folder that another device removed says so`() =
        runBlocking {
            val made = a.folders.create("New", null, ordered = true)
            a.folders.addWorks(made, listOf(11, 12))
            val vm = folderModel(made)
            val watching = launch(Dispatchers.Default) { vm.state.collect {} }
            withTimeout(10_000) { vm.state.first { it.unknownWorks == 2 } }
            a.folders.delete(made)

            vm.remove(11)

            val said = withTimeout(10_000) { vm.state.first { it.message != null } }.message
            assertEquals(R.string.folder_refused_gone, said!!.textRes)
            watching.cancel()
        }

    @Test fun `two folders moved into each other on two devices are shown, moved and deleted all the same`() =
        runBlocking {
            fun row(
                id: Long,
                parent: Long,
            ) = CollectionEntity(1, id, parent, "F$id", null, "folder", false, "private", null, null, 0, 1, 1, false)
            val personal = a.db.personal()
            personal.upsertCollection(row(1, parent = 2))
            personal.upsertCollection(row(2, parent = 1))
            personal.upsertCollection(row(3, parent = 1).copy(parentId = null))
            withTimeout(10_000) {
                val folders = a.folders.observeFolders().first()
                val rows = treeOf(folders)
                assertEquals(setOf(1L, 2L, 3L), rows.map { it.folder.id }.toSet())
                assertEquals(3, rows.size)
                assertEquals(listOf(3L), movableTargets(rows, 1).map { it.folder.id })
                expectThrows<FolderException> { a.folders.move(1, 2) }
                a.folders.move(1, 3)
                assertEquals(3L, personal.collection(1, 1)!!.parentId)
                personal.upsertCollection(row(1, parent = 2))
                a.folders.delete(1)
            }
            assertEquals(listOf(3L), personal.collections(1).map { it.id })
        }
}
