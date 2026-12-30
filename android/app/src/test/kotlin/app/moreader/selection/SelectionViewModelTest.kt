package app.moreader.selection

import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.viewModelScope
import app.moreader.data.api.ApiException
import app.moreader.data.api.ApiJson
import app.moreader.data.api.HideRequestDto
import app.moreader.data.api.SeriesPageDto
import app.moreader.data.db.HiddenWorkEntity
import app.moreader.data.repo.LibraryRepository
import app.moreader.data.repo.SelectionRepository
import app.moreader.data.repo.SeriesCache
import app.moreader.data.repo.SeriesRepository
import app.moreader.data.sync.OutboxKinds
import app.moreader.support.AccountFixture
import app.moreader.support.FakeServer
import app.moreader.support.Json
import app.moreader.ui.library.LibraryView
import app.moreader.ui.library.SelectionDialog
import app.moreader.ui.library.SelectionSearch
import app.moreader.ui.library.SelectionViewModel
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.job
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.setMain
import kotlinx.coroutines.withTimeout
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

/** Selecting many (ADR 0028): what "all" is, and hiding and putting in folders, online and offline. */
@RunWith(RobolectricTestRunner::class)
class SelectionViewModelTest {
    @get:Rule val folder = TemporaryFolder()

    private val fake = FakeServer()
    private lateinit var a: AccountFixture

    @Before fun setUp() {
        Dispatchers.setMain(Dispatchers.Unconfined)
        fake.start()
        a = AccountFixture(fake, folder.newFolder("files"))
    }

    /** What the tests made: it listens to the database, so it ends before that closes. */
    private val models = mutableListOf<SelectionViewModel>()

    @After fun tearDown() {
        runBlocking {
            models.forEach {
                it.viewModelScope.coroutineContext.job
                    .cancelAndJoin()
            }
        }
        a.close()
        fake.stop()
        Dispatchers.resetMain()
    }

    private val seriesLoads = MutableSharedFlow<Unit>(extraBufferCapacity = 1)

    private fun model(saved: SavedStateHandle = SavedStateHandle()): SelectionViewModel {
        val library = LibraryRepository(a.session(), a.api, a.db, onUnauthorized = {})
        val series = SeriesRepository(a.api, SeriesCache(a.db.journal(), 1), onUnauthorized = {})
        return SelectionViewModel(
            SelectionRepository(a.api, library, series, a.hidden),
            a.hidden,
            a.folders,
            saved,
            serverSeriesLoads = seriesLoads,
        ).also { models += it }
    }

    private fun <T> await(block: suspend () -> T): T = runBlocking { withTimeout(10_000) { block() } }

    /**
     * The value of [of] that fits, once the action that brought it is over. It is there a moment before that, and what is asked
     * of a busy model is not done: on the app's one main thread nothing gets in between, but this test is another thread.
     */
    private fun <T> SelectionViewModel.settled(
        of: StateFlow<T>,
        fits: (T) -> Boolean,
    ): T = await { of.first { fits(it) }.also { busy.first { !it } } }

    private fun SelectionViewModel.selected(count: Int) = await { selection.first { it.ids.size == count } }

    /** Stores books as if they had been listed: what "all" means offline. */
    private fun cache(vararg ids: Long) =
        runBlocking {
            val dtos = ids.joinToString(",") { Json.work(it, "Book $it") }
            val items = ApiJson.parseToJsonElement("[$dtos]")
            val works =
                ApiJson.decodeFromJsonElement(
                    kotlinx.serialization.builtins.ListSerializer(
                        app.moreader.data.api.WorkSummaryDto
                            .serializer(),
                    ),
                    items,
                )
            a.db.library().upsertWorks(works.map { a.mappers.toEntity(it, 1) })
        }

    private fun cacheWork(
        id: Long,
        series: Long,
    ) {
        cache(id)
        runBlocking {
            val row = a.db.library().work(1, id)!!
            a.db.library().upsertWorks(listOf(row.copy(seriesId = series, seriesName = "Series $series")))
        }
    }

    /** A series whose stored list says [listed] visible volumes, of which [works] are stored as books. */
    private fun cacheSeries(
        id: Long,
        works: Int,
        listed: Int,
    ) {
        repeat(works) { cacheWork(id * 10 + it + 1, series = id) }
        runBlocking {
            SeriesCache(a.db.journal(), 1).write(
                "series:list:false",
                SeriesPageDto.serializer(),
                ApiJson.decodeFromString(
                    SeriesPageDto.serializer(),
                    """{"total":1,"limit":50,"offset":0,"items":[{"id":$id,"name":"S","work_count":$listed,"finished_count":0}]}""",
                ),
            )
        }
    }

    private fun hiddenIds() = runBlocking { a.hidden.hiddenIds() }

    private fun posted(path: String) =
        fake.requests
            .filter { it.method == "POST" && it.url.encodedPath == path }
            .map { ApiJson.decodeFromString(HideRequestDto.serializer(), it.body!!.utf8()).workIds }

    @Test fun `select all takes every match, also what is not loaded, and a new search adds to it`() {
        fake.on("GET", "/api/v1/works/ids") { request ->
            val ids = if (request.url.queryParameter("q") == "dune") "[900]" else (1..300).joinToString(",", "[", "]")
            FakeServer.jsonResponse("""{"total":300,"ids":$ids}""")
        }
        val model = model()
        model.selectAll()
        model.selected(300)

        model.onSearch(SelectionSearch(query = "dune"))
        model.selectAll()

        model.selected(301)
    }

    @Test fun `without the server, or with one that has no such route, all is what is stored`() {
        cache(1, 2, 3)
        runBlocking { a.hidden.hide(2) }
        // Nothing routed: 404.
        val model = model()

        model.selectAll()
        assertEquals(setOf(1L, 3L), model.selected(2).ids)

        // A 0.1.8 server takes "ids" for the id of a book.
        fake.json("GET", "/api/v1/works/ids", """{"error":"invalid_request","message":"Invalid id"}""", 400)
        model.clear()
        model.selectAll()
        assertEquals(setOf(1L, 3L), model.selected(2).ids)
    }

    @Test fun `a refusal is said, and the selection stays`() {
        fake.json("GET", "/api/v1/works/ids", """{"error":"rate_limited","message":"slow down"}""", 429)
        val model = model()
        model.toggle(5)

        model.selectAll()

        assertTrue(model.settled(model.message) { it != null }!!.failure is ApiException)
        assertEquals(setOf(5L), model.selection.value.ids)
    }

    @Test fun `ending the selection while the volumes are asked for stops the action`() {
        val asked = CountDownLatch(1)
        val answer = CountDownLatch(1)
        fake.on("POST", "/api/v1/series/works") {
            asked.countDown()
            answer.await(10, TimeUnit.SECONDS)
            FakeServer.jsonResponse("""{"ids":[41]}""")
        }
        val model = model()
        model.onSearch(SelectionSearch(view = LibraryView.Series))
        model.toggle(4)
        model.hide()
        assertTrue(asked.await(10, TimeUnit.SECONDS))

        model.clear()
        answer.countDown()
        await { model.busy.first { !it } }

        assertEquals(emptySet<Long>(), hiddenIds())
        assertEquals(null, model.dialog.value)
        assertEquals(null, model.message.value)
    }

    @Test fun `a folder that got its real id while the picker was open still takes the books`() {
        runBlocking { a.folders.create("To read", null) }
        val model = model()
        model.toggle(5)
        model.chooseFolder()
        val asked = model.settled(model.dialog) { it != null } as SelectionDialog.ChooseFolder
        fake.json(
            "POST",
            "/api/v1/collections",
            """{"id":100,"name":"To read","kind":"folder","ordered":false,"visibility":"private","position":0,""" +
                """"owner":"arthur","mine":true,"created_at":1,"updated_at":1}""",
            201,
        )
        assertEquals(1, runBlocking { a.drain() }.sent)

        model.addToFolder(asked.folders.single())

        model.settled(model.message) { it?.addedTo == "To read" }
        assertEquals(
            listOf(5L),
            runBlocking {
                a.db
                    .personal()
                    .collectionWorks(1, 100)
                    .map { it.workId }
            },
        )
    }

    @Test fun `offline, a series with a hidden volume and a missing one is not passed as complete`() {
        cacheSeries(9, works = 2, listed = 2)
        runBlocking { a.hidden.hide(91) }
        val model = model()
        model.onSearch(SelectionSearch(view = LibraryView.Series))
        model.toggle(9)

        model.hide()

        assertTrue(model.settled(model.message) { it != null }!!.unknownSeries)
    }

    @Test fun `switching to Series ends the selection, and it comes back after the process died`() {
        val saved = SavedStateHandle()
        val model = model(saved)
        model.toggle(4)
        model.toggle(-2)

        assertEquals(setOf(4L, -2L), model(saved).selection.value.ids)

        model.onSearch(SelectionSearch(view = LibraryView.Series))
        assertTrue(
            model.selection.value.ids
                .isEmpty(),
        )
    }

    @Test fun `hide asks for more than one, leaves phone books out, and Undo before sending ends with only the old one hidden`() {
        runBlocking {
            a.db.personal().upsertHidden(HiddenWorkEntity(1, 7, 1, 1, deleted = false))
        }
        val model = model()
        listOf(7L, 8L, 9L, -3L).forEach(model::toggle)

        model.hide()
        val asked = model.settled(model.dialog) { it is SelectionDialog.ConfirmHide } as SelectionDialog.ConfirmHide
        assertEquals(1, asked.skipped)
        model.confirmHide()
        val message = model.settled(model.message) { it != null }!!
        assertEquals(listOf(8L, 9L), message.undo)
        assertEquals(setOf(7L, 8L, 9L), hiddenIds())
        assertTrue(
            model.selection.value.ids
                .isEmpty(),
        )

        model.undo(message)
        model.settled(model.message) { it?.shown == 2 }
        assertEquals(setOf(7L), hiddenIds())

        fake.json("POST", "/api/v1/me/hidden", """{"hidden":2,"work_ids":[8,9]}""")
        fake.json("POST", "/api/v1/me/hidden/remove", """{"shown":2}""")
        runBlocking { a.drain() }
        assertEquals(listOf("/api/v1/me/hidden", "/api/v1/me/hidden/remove"), fake.requests.map { it.url.encodedPath })
        assertEquals(setOf(7L), hiddenIds())
        assertEquals(0, runBlocking { a.db.outbox().countAll() })
    }

    @Test fun `many are sent 500 at a time, and one the server refuses does not keep the others out`() {
        fake.on("POST", "/api/v1/me/hidden") { request ->
            val ids = ApiJson.decodeFromString(HideRequestDto.serializer(), request.body!!.utf8()).workIds
            if (600L in ids) {
                FakeServer.jsonResponse("""{"error":"not_found","message":"no"}""", 404)
            } else {
                FakeServer.jsonResponse("""{"hidden":${ids.size}}""")
            }
        }
        runBlocking { a.hidden.hideAll((1L..1200L).toList()) }

        val result = runBlocking { a.drain() }

        assertEquals(3, result.sent)
        assertTrue(posted("/api/v1/me/hidden").all { it.size <= 500 })
        assertEquals((1L..1200L).toSet() - 600L, hiddenIds())
    }

    @Test fun `a server without the batch unhide is asked one at a time`() {
        runBlocking {
            a.hidden.hideAll(listOf(1, 2))
            a.hidden.unhideAll(listOf(1, 2))
        }
        fake.json("POST", "/api/v1/me/hidden", """{"hidden":2}""")
        fake.json("DELETE", "/api/v1/me/hidden/1", "", 204)
        // A 0.1.8 server has DELETE /me/hidden/{work_id} on that path, so a POST to "remove" is 405.
        fake.json("POST", "/api/v1/me/hidden/remove", "", 405)

        val result = runBlocking { a.drain() }

        assertEquals(2, result.sent)
        assertEquals(
            listOf("/api/v1/me/hidden/1", "/api/v1/me/hidden/2"),
            fake.requests
                .filter {
                    it.method == "DELETE"
                }.map { it.url.encodedPath },
        )
    }

    @Test fun `a folder made offline takes the selection, in the order selected`() {
        val id = runBlocking { a.folders.create("To read", null) }
        val model = model()
        listOf(5L, 3L, -1L).forEach(model::toggle)

        model.chooseFolder()
        val asked = model.settled(model.dialog) { it != null } as SelectionDialog.ChooseFolder
        model.addToFolder(asked.folders.single())

        assertEquals("To read", model.settled(model.message) { it != null }!!.addedTo)
        assertEquals(
            listOf(5L, 3L),
            runBlocking {
                a.db
                    .personal()
                    .collectionWorks(1, id)
                    .map { it.workId }
            },
        )
        assertEquals(
            listOf(OutboxKinds.COLLECTION_CREATE, OutboxKinds.COLLECTION_WORKS_ADD),
            runBlocking {
                a.db
                    .outbox()
                    .all(1, 7)
                    .map { it.kind }
            },
        )
    }

    @Test fun `series mean all their volumes, asked of the server, and nothing is done when they are not known`() {
        val model = model()
        model.onSearch(SelectionSearch(view = LibraryView.Series))
        model.toggle(4)

        model.hide()
        assertTrue(model.settled(model.message) { it != null }!!.unknownSeries)
        assertEquals(emptySet<Long>(), hiddenIds())

        fake.json("POST", "/api/v1/series/works", """{"ids":[41,42]}""")
        model.hide()
        model.settled(model.dialog) { it != null }
        model.confirmHide()
        model.settled(model.message) { it?.hidden == 2 }
        assertEquals(setOf(41L, 42L), hiddenIds())
        await { model.hiddenSeries.first { it == setOf(4L) } }

        // A volume shown again from its page brings the series back.
        cacheWork(41, series = 4)
        runBlocking { a.hidden.unhide(41) }
        await { model.hiddenSeries.first { it.isEmpty() } }
    }

    @Test fun `a series hidden here is left to the server's list once nothing waits to be sent`() {
        fake.json("POST", "/api/v1/series/works", """{"ids":[41]}""")
        fake.json("POST", "/api/v1/me/hidden", """{"hidden":1,"work_ids":[41]}""")
        val model = model()
        model.onSearch(SelectionSearch(view = LibraryView.Series))
        model.toggle(4)
        model.hide()
        await { model.hiddenSeries.first { it == setOf(4L) } }

        seriesLoads.tryEmit(Unit)
        assertEquals(setOf(4L), model.hiddenSeries.value)

        runBlocking { a.drain() }
        seriesLoads.tryEmit(Unit)
        await { model.hiddenSeries.first { it.isEmpty() } }
    }
}
