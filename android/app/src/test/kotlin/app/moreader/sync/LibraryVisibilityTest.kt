package app.moreader.sync

import androidx.paging.PagingSource
import app.moreader.data.db.ItemEntity
import app.moreader.data.db.OutboxEntity
import app.moreader.data.db.WorkEntity
import app.moreader.data.db.WorkLibraryEntity
import app.moreader.data.repo.WorkQueries
import app.moreader.data.repo.WorksPagingSource
import app.moreader.data.sync.OutboxKinds
import app.moreader.support.AccountFixture
import app.moreader.support.FakeServer
import app.moreader.support.Json
import app.moreader.support.expectThrows
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import java.io.IOException

/** The libraries the user unticked: sync, the outbox, and leaving their books out of what is cached. */
@RunWith(RobolectricTestRunner::class)
class LibraryVisibilityTest {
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

    private val visibility get() = a.db.visibility()

    private fun changes(
        hidden: String?,
        resync: Boolean = false,
    ) = """{"server_time":100,"reviews":[],"reads":[],"collections":[],"collection_works":[],"hidden_works":[],""" +
        """"annotations":[],"resync":$resync""" + (hidden?.let { ""","hidden_libraries":[$it]""" } ?: "") + "}"

    private fun serve(
        hidden: String?,
        resync: Boolean = false,
    ) {
        fake.on("GET", "/api/v1/me/changes") { request ->
            val again = request.url.queryParameter("since") == "0"
            FakeServer.jsonResponse(changes(hidden, resync && !again))
        }
        fake.json("GET", "/api/v1/progress", """{"server_time":100,"progress":[]}""")
    }

    /** Library 1 holds works 1 and 2, library 2 holds works 2 and 3. */
    private fun serveLibraries() {
        fake.json(
            "GET",
            "/api/v1/libraries/summary",
            """[{"id":1,"name":"Books","work_count":2,"hidden":false},{"id":2,"name":"Comics","work_count":2,"hidden":false}]""",
        )
        fake.on("GET", "/api/v1/works") { request ->
            val works =
                when (request.url.queryParameter("library_id")) {
                    "1" -> arrayOf(Json.work(1, "One"), Json.work(2, "Two"))
                    else -> arrayOf(Json.work(2, "Two"), Json.work(3, "Three"))
                }
            FakeServer.jsonResponse(Json.page(2, 0, *works))
        }
    }

    private fun work(id: Long) =
        WorkEntity(1, id, "W$id", null, "[]", null, ",epub,", false, null, null, null, null, null, "w$id", "w$id", 1)

    private suspend fun outbox(): List<OutboxEntity> = a.db.outbox().all(1, 7)

    private suspend fun excluded() = a.libraries.observeExcludedWorkIds().first()

    @Test fun `a pull takes the server's list, and a server that sends none changes nothing`() =
        runBlocking {
            serve("2")
            serveLibraries()
            a.sync.sync()
            assertEquals(listOf(2L), visibility.hiddenLibraries(1))
            // Something is unticked: the membership was fetched, and work 3 is only in library 2.
            assertEquals(setOf(3L), excluded())

            serve(null)
            a.sync.sync()
            assertEquals(listOf(2L), visibility.hiddenLibraries(1))

            serve("")
            a.sync.sync()
            assertEquals(emptyList<Long>(), visibility.hiddenLibraries(1))
            assertEquals(emptySet<Long>(), excluded())
        }

    @Test fun `a choice that has not reached the server is not undone by a pull`() =
        runBlocking {
            a.libraries.setShown(1, false)
            serve("")
            // The server cannot take the choice yet.
            fake.json("PUT", "/api/v1/me/libraries", """{"error":"busy","message":"no"}""", 503)
            serveLibraries()
            a.sync.sync()
            assertEquals(listOf(1L), visibility.hiddenLibraries(1))
            assertEquals(1, outbox().size)
        }

    @Test fun `ticking queues the whole list, the latest only, and sends it`() =
        runBlocking {
            a.libraries.setShown(2, false)
            a.libraries.setShown(1, false)
            a.libraries.setShown(1, false) // nothing changes, nothing is queued again
            assertEquals(listOf(1L, 2L), visibility.hiddenLibraries(1))
            assertEquals(listOf(OutboxKinds.LIBRARIES_PUT), outbox().map { it.kind })

            fake.json("PUT", "/api/v1/me/libraries", """{"hidden_library_ids":[1,2]}""")
            a.drain()
            val put = fake.requests.single { it.method == "PUT" }
            assertEquals("""{"hidden_library_ids":[1,2]}""", put.body?.utf8())
            assertEquals(1, a.libraries.sent.value)
            assertTrue(outbox().isEmpty())

            a.libraries.setShown(1, true)
            a.libraries.setShown(2, true)
            fake.json("PUT", "/api/v1/me/libraries", """{"hidden_library_ids":[]}""")
            a.drain()
            assertEquals(
                """{"hidden_library_ids":[]}""",
                fake.requests
                    .last()
                    .body
                    ?.utf8(),
            )
        }

    @Test fun `a refused choice goes back to what the server has`() =
        runBlocking {
            a.libraries.setShown(9, false)
            fake.json("PUT", "/api/v1/me/libraries", """{"error":"not_found","message":"No such library"}""", 404)
            fake.json("GET", "/api/v1/me/libraries", """{"hidden_library_ids":[2]}""")
            a.drain()
            assertEquals(listOf(2L), visibility.hiddenLibraries(1))
            assertTrue(outbox().isEmpty())
        }

    @Test fun `a work is left out only when everything known of it is in unticked libraries`() =
        runBlocking {
            visibility.replaceWorkLibraries(
                1,
                listOf(WorkLibraryEntity(1, 1, 1), WorkLibraryEntity(1, 2, 1), WorkLibraryEntity(1, 2, 2), WorkLibraryEntity(1, 3, 2)),
            )
            // Work 4 is known only from its detail (an item in library 1), work 5 not at all.
            a.db.library().upsertItems(listOf(ItemEntity(1, 40, 4, 1, "epub", 1, false, 0, null, null)))
            a.db.library().upsertWorks((1L..5L).map(::work))
            assertEquals(emptySet<Long>(), excluded())

            a.libraries.setShown(1, false)
            assertEquals(setOf(1L, 4L), excluded())

            // The offline list leaves them out too, unless hidden books are shown.
            suspend fun offline(includeHidden: Boolean) =
                a.db
                    .library()
                    .rawWorks(WorkQueries.page(1, null, null, 50, 0, includeHidden))
                    .map { it.id }
            assertEquals(listOf(2L, 3L, 5L), offline(false))
            assertEquals(listOf(1L, 2L, 3L, 4L, 5L), offline(true))

            a.libraries.setShown(1, true)
            assertEquals(emptySet<Long>(), excluded())
        }

    @Test fun `a page that is all unticked is skipped, so the list does not stop short`() =
        runBlocking {
            fake.on("GET", "/api/v1/works") { request ->
                val offset = request.url.queryParameter("offset")!!.toInt()
                FakeServer.jsonResponse(Json.page(2, offset, Json.work(offset + 1L, "W")))
            }
            val source =
                WorksPagingSource(a.api, a.db.library(), a.mappers, 1, null, null, {}, {}, { 0 }, excluded = setOf(1L))
            val page = source.load(PagingSource.LoadParams.Refresh(null, 1, false)) as PagingSource.LoadResult.Page
            assertEquals(listOf(2L), page.data.map { it.id })
            assertEquals(null, page.nextKey)
        }

    @Test fun `the settings screen's refresh fetches libraries, the choice and which works they hold`() =
        runBlocking {
            serveLibraries()
            fake.json("GET", "/api/v1/me/libraries", """{"hidden_library_ids":[1]}""")
            a.libraries.refresh()
            val mine = a.libraries.observeLibraries().first()
            assertEquals(listOf("Books" to false, "Comics" to true), mine.map { it.name to it.shown })
            assertEquals(setOf(1L), excluded())

            // Offline: what was fetched stays.
            fake.stop()
            expectThrows<IOException> { a.libraries.refresh() }
            assertEquals(setOf(1L), excluded())
        }

    @Test fun `a resync drops the cached libraries but keeps the choice`() =
        runBlocking {
            visibility.replaceHiddenLibraries(1, listOf(2))
            visibility.replaceWorkLibraries(1, listOf(WorkLibraryEntity(1, 99, 2)))
            serve("2", resync = true)
            serveLibraries()
            a.sync.sync()
            assertEquals(listOf(2L), visibility.hiddenLibraries(1))
            assertEquals(setOf(3L), excluded())
        }

    @Test fun `signing out forgets the choice and the cache`() =
        runBlocking {
            visibility.replaceHiddenLibraries(1, listOf(2))
            visibility.replaceWorkLibraries(1, listOf(WorkLibraryEntity(1, 9, 2)))
            visibility.wipeServer(1)
            assertEquals(emptyList<Long>(), visibility.hiddenLibraries(1))
            assertEquals(emptySet<Long>(), excluded())
        }
}
