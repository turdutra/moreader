package app.moreader.entries

import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.viewModelScope
import androidx.paging.testing.asSnapshot
import app.moreader.data.api.ApiJson
import app.moreader.data.db.HiddenWorkEntity
import app.moreader.data.db.WorkEntity
import app.moreader.data.library.FilterOptions
import app.moreader.data.library.LibraryFilter
import app.moreader.data.library.LibraryFilters
import app.moreader.data.library.LibrarySort
import app.moreader.data.model.ItemKind
import app.moreader.data.model.LibraryCard
import app.moreader.data.model.SeriesEntry
import app.moreader.data.model.WorkSummary
import app.moreader.data.repo.LibraryRepository
import app.moreader.data.repo.Mappers
import app.moreader.data.repo.SelectionRepository
import app.moreader.data.repo.SeriesRepository
import app.moreader.support.AccountFixture
import app.moreader.support.FakeServer
import app.moreader.support.Json
import app.moreader.support.services
import app.moreader.ui.library.LibraryView
import app.moreader.ui.library.LibraryViewModel
import app.moreader.ui.library.SelectionSearch
import app.moreader.ui.library.SelectionViewModel
import app.moreader.ui.library.VolatileViewStore
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.flowOf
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

/** Books and series in one list (ADR 0034) from what the phone stores, and from the server. */
@RunWith(RobolectricTestRunner::class)
class LibraryEntriesRepositoryTest {
    @get:Rule val folder = TemporaryFolder()

    private val fake = FakeServer()
    private lateinit var a: AccountFixture
    private lateinit var repo: LibraryRepository
    private val jobs = mutableListOf<kotlinx.coroutines.CoroutineScope>()

    @Before fun setUp() {
        Dispatchers.setMain(Dispatchers.Unconfined)
        fake.start()
        a = AccountFixture(fake, folder.newFolder("files"))
        repo = LibraryRepository(a.session(), a.api, a.db, onUnauthorized = {})
    }

    @After fun tearDown() {
        runBlocking { jobs.forEach { it.coroutineContext.job.cancelAndJoin() } }
        a.close()
        fake.stop()
        Dispatchers.resetMain()
    }

    private fun <T> await(block: suspend () -> T): T = runBlocking { withTimeout(10_000) { block() } }

    private fun row(
        id: Long,
        title: String,
        series: Long? = null,
        seriesName: String? = null,
        volume: Double? = null,
        kinds: String = ",epub,",
        readStatus: String? = null,
    ) = WorkEntity(
        serverId = 1,
        id = id,
        title = title,
        subtitle = null,
        contributorsJson = "[]",
        coverPath = "/api/v1/works/$id/cover",
        kinds = kinds,
        missing = false,
        ratingHalfStars = null,
        readStatus = readStatus,
        seriesId = series,
        seriesName = seriesName,
        seriesIndex = null,
        sortTitle = Mappers.sortKey(title),
        searchText = Mappers.searchText(title, null, emptyList()),
        cachedAt = 0,
        volumeNumber = volume,
    )

    private fun storeShelf() =
        runBlocking {
            a.db.library().putWorks(
                Shelf.books.map {
                    row(it.id, it.title, it.seriesId, it.seriesName, it.volume).copy(
                        authorSort = it.author,
                        addedAt = it.addedAt,
                        lastReadAt = it.lastReadAt,
                        publishedYear = it.publishedYear,
                        ratingHalfStars = it.rating,
                    )
                },
            )
        }

    private fun names(cards: List<LibraryCard>) =
        cards.joinToString(" ") {
            when (it) {
                is SeriesEntry -> "[${it.name}]"
                is WorkSummary -> it.title
            }
        }

    @Test fun `without the server the stored library is put together as the server would`() {
        storeShelf()
        fake.stop()
        for ((wire, expected) in Shelf.orders) {
            val cards = await { repo.entries(null, sort = LibrarySort.parse(wire)).asSnapshot() }
            assertEquals(wire, expected, names(cards))
        }
    }

    @Test fun `a stored series card counts, has a cover and formats, and shrinks to its one matching book`() {
        runBlocking {
            a.db.library().putWorks(
                listOf(
                    row(1, "Gunslinger", 9, "Dark Tower", 1.0, readStatus = "finished"),
                    row(2, "Drawing", 9, "Dark Tower", 2.0, kinds = ",audio,epub,"),
                    row(3, "Waste Lands", 9, "Dark Tower", 3.0),
                ),
            )
        }
        fake.stop()
        val series = await { repo.entries(null).asSnapshot() }.single() as SeriesEntry
        assertEquals(listOf(3, 3, 1), listOf(series.workCount, series.matchingCount, series.finishedCount))
        assertEquals(listOf(ItemKind.Audio, ItemKind.Epub), series.kinds)
        assertTrue(series.coverUrl!!.contains("/works/1/cover"))

        val audio = await { repo.entries(null, LibraryFilter(formats = setOf(ItemKind.Audio))).asSnapshot() }
        assertEquals("Drawing", names(audio))
        // A word of the search may be the series'.
        assertEquals("[Dark Tower]", names(await { repo.entries("tower").asSnapshot() }))
        assertEquals("Drawing", names(await { repo.entries("tower drawing").asSnapshot() }))

        // A hidden book leaves the card and its counts, unless hidden ones are shown.
        runBlocking { a.db.personal().upsertHidden(HiddenWorkEntity(1, 3, 1, 1, deleted = false)) }
        val fewer = await { repo.entries(null).asSnapshot() }.single() as SeriesEntry
        assertEquals(2, fewer.workCount)

        val detail = await { repo.storedSeries(9) }!!
        assertEquals(listOf(1L, 2L), detail.volumes.map { it.workId })
    }

    private fun serverLibrary() {
        fake.json(
            "GET",
            "/api/v1/library",
            """{"total":2,"work_total":3,"limit":50,"offset":0,"items":[
               {"series":{"id":9,"name":"Dark Tower","work_count":3,"finished_count":1,"matching_count":2,
                "cover_url":"/api/v1/works/1/cover","kinds":["audio","epub"]}},
               {"work":${Json.work(7, "Emma")}}]}""",
        )
        fake.json(
            "GET",
            "/api/v1/works",
            Json.page(
                3,
                0,
                *listOf(1L, 2L, 3L)
                    .map { Json.work(it, "Tower $it").dropLast(1) + ""","series":{"id":9,"name":"Dark Tower"}}""" }
                    .toTypedArray(),
            ),
        )
    }

    @Test fun `the server's cards are shown as it says, and the books of its series are stored`() {
        serverLibrary()
        // The books are stored while the list is open: leaving it ends that, and the next time it is asked again.
        val cards =
            await {
                repo.entries(null).asSnapshot {
                    while (a.db.library().work(1, 3) == null) kotlinx.coroutines.delay(20)
                }
            }
        assertEquals("[Dark Tower] Emma", names(cards))
        val series = cards.first() as SeriesEntry
        assertEquals(listOf(3, 2, 1), listOf(series.workCount, series.matchingCount, series.finishedCount))
        val asked = fake.requests.first { it.url.encodedPath == "/api/v1/works" }
        assertEquals("""{"any":[{"series":9}]}""", asked.url.queryParameter("filter"))
        assertEquals("true", asked.url.queryParameter("include_hidden"))
    }

    private fun filtersSaying(entries: Boolean): LibraryFilters =
        object : LibraryFilters {
            override val saved: Flow<LibraryFilter> = flowOf(LibraryFilter.NONE)
            override val options: Flow<FilterOptions> = flowOf(FilterOptions())
            override val savedSort: Flow<LibrarySort> = flowOf(LibrarySort.DEFAULT)
            override val entries: Flow<Boolean?> = flowOf(entries)

            override suspend fun saveSort(sort: LibrarySort) = Unit

            override suspend fun save(filter: LibraryFilter) = Unit

            override suspend fun refresh() = Unit
        }

    private fun viewModel(
        entries: Boolean,
        saved: LibraryView,
    ) = LibraryViewModel(repo, viewStore = VolatileViewStore(saved), filters = filtersSaying(entries))
        .also { jobs += it.viewModelScope }

    @Test fun `an older server keeps the Series view and is asked for books only`() {
        fake.json("GET", "/api/v1/works", Json.page(1, 0, Json.work(7, "Emma")))
        val old = viewModel(entries = false, saved = LibraryView.Series)
        assertEquals(LibraryView.Series, old.view.value)
        old.onViewChange(LibraryView.Books)
        assertEquals(
            "Emma",
            names(
                await {
                    old.works
                        .first()
                        .let { kotlinx.coroutines.flow.flowOf(it) }
                        .asSnapshot()
                },
            ),
        )
        assertTrue(fake.requests.none { it.url.encodedPath == "/api/v1/library" })
    }

    @Test fun `a saved Series view opens Books where series are among the books`() {
        val model = viewModel(entries = true, saved = LibraryView.Series)
        assertEquals(LibraryView.Books, model.view.value)
        model.onViewChange(LibraryView.Series)
        assertEquals(LibraryView.Books, model.view.value)
    }

    @Test fun `what the server can do is kept for offline`() {
        fake.json(
            "GET",
            "/api/v1/info",
            """{"name":"s","version":"1","setup_required":false,"features":{"send_to_ereader":false,"library_entries":true}}""",
        )
        val filters = a.services().filters!!
        assertEquals(null, await { filters.entries.first() })
        await { filters.refresh() }
        assertEquals(true, await { filters.entries.first { it != null } })
        fake.json("GET", "/api/v1/info", Json.SERVER_INFO)
        await { filters.refresh() }
        assertEquals(false, await { filters.entries.first { it == false } })
    }

    private fun selection(): SelectionViewModel {
        val series = SeriesRepository(a.api, onUnauthorized = {})
        return SelectionViewModel(SelectionRepository(a.api, repo, series, a.hidden), a.hidden, a.folders, SavedStateHandle())
            .also {
                jobs += it.viewModelScope
                it.onSearch(SelectionSearch(entries = true))
            }
    }

    @Test fun `a series card selects the books the server says match, and Select all takes the cards' books`() {
        fake.on("GET", "/api/v1/library/ids") {
            val one = it.url.queryParameter("filter")?.contains("series") == true
            FakeServer.jsonResponse(if (one) """{"total":2,"ids":[1,2]}""" else """{"total":3,"ids":[1,2,7]}""")
        }
        val model = selection()
        model.toggleSeries(9)
        assertTrue(model.selection.value.active)
        assertEquals(setOf(1L, 2L), await { model.selection.first { it.ids.size == 2 } }.ids)
        assertEquals(
            """{"all":[{"series":9}]}""",
            fake.requests
                .last()
                .url
                .queryParameter("filter"),
        )
        model.selectAll()
        assertEquals(setOf(1L, 2L, 7L), await { model.selection.first { it.ids.size == 3 } }.ids)
        model.toggleSeries(9)
        assertEquals(setOf(7L), model.selection.value.ids)
    }

    @Test fun `offline a series card selects its stored matching books`() {
        storeShelf()
        fake.stop()
        val model = selection()
        model.toggleSeries(Shelf.ZETA)
        assertEquals(setOf(7L, 8L), await { model.selection.first { it.ids.isNotEmpty() } }.ids)
        model.selectAll()
        await { model.selection.first { it.ids.size == 8 } }
        // Select all follows the cards: the first series is after the three books before it by title.
        assertEquals(listOf(1L, 2L), runBlocking { repo.cachedEntryIds(null, LibraryFilter.NONE) }.subList(3, 5))
    }

    @Test fun `On this phone puts the books that are here together too`() {
        storeShelf()
        val here = runBlocking { a.db.library().worksByIds(1, listOf(1, 2, 3, 4)) }.map { a.mappers.toModel(it) }
        val cards = runBlocking { repo.phoneCards(here, LibrarySort.DEFAULT, includeHidden = false) }
        assertEquals("Alpha Delta [Middle]", names(cards))
        val alone = runBlocking { repo.phoneCards(here.filter { it.id == 1L }, LibrarySort.DEFAULT, includeHidden = false) }
        assertEquals("Zulu", names(alone))
    }

    @Test fun `the server's answer for the features decodes without them`() {
        val info = ApiJson.decodeFromString(
            app.moreader.data.api.ServerInfoDto
                .serializer(),
            Json.SERVER_INFO,
        )
        assertEquals(null, info.features)
    }
}
