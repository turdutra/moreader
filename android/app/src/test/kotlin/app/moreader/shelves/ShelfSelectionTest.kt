package app.moreader.shelves

import androidx.lifecycle.SavedStateHandle
import app.moreader.data.db.CollectionEntity
import app.moreader.data.db.DownloadEntity
import app.moreader.data.db.WorkEntity
import app.moreader.data.download.DownloadState
import app.moreader.data.library.LibraryFilter
import app.moreader.data.library.LibrarySort
import app.moreader.data.repo.LibraryRepository
import app.moreader.data.repo.Mappers
import app.moreader.data.repo.SelectionRepository
import app.moreader.data.repo.SeriesCache
import app.moreader.data.repo.SeriesRepository
import app.moreader.support.AccountFixture
import app.moreader.support.FakeServer
import app.moreader.support.services
import app.moreader.support.stop
import app.moreader.ui.library.LibraryView
import app.moreader.ui.library.SelectionSearch
import app.moreader.ui.library.SelectionViewModel
import app.moreader.ui.library.ShelfState
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.setMain
import kotlinx.coroutines.withTimeout
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/** What is selected on a shelf is what is listed (ADR 0036): hiding must never reach a book that was not on screen. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
class ShelfSelectionTest {
    @get:Rule val folder = TemporaryFolder()
    private val fake = FakeServer()
    private lateinit var a: AccountFixture
    private lateinit var library: LibraryRepository
    private lateinit var selecting: SelectionRepository
    private val models = mutableListOf<SelectionViewModel>()
    private val shelf = LibraryFilter(shelves = setOf(5))

    /** Three books of one series, two of them on the shelf. */
    @Before fun setUp() {
        Dispatchers.setMain(Dispatchers.Unconfined)
        fake.start()
        a = AccountFixture(fake, folder.newFolder("files"))
        library = LibraryRepository(a.session(), a.api, a.db, onUnauthorized = {})
        val series = SeriesRepository(a.api, SeriesCache(a.db.journal(), 1), onUnauthorized = {})
        selecting = SelectionRepository(a.api, library, series, a.hidden, local = a.services(a.phone).localBooks)
        runBlocking {
            a.db.library().putWorks((1L..3L).map(::work))
            a.db.personal().upsertCollection(
                CollectionEntity(1, 5, null, "Trip", null, "folder", false, "private", null, null, 0, 1, 1, false),
            )
            a.folders.addWorks(5, listOf(1, 2))
        }
        // The server has not heard that the third was taken off.
        fake.json("GET", "/api/v1/library/ids", """{"total":3,"ids":[1,2,3]}""")
    }

    @After fun tearDown() {
        stop(models)
        a.close()
        fake.stop()
        Dispatchers.resetMain()
    }

    private fun work(id: Long) =
        WorkEntity(
            serverId = 1,
            id = id,
            title = "Vol. $id",
            subtitle = null,
            contributorsJson = "[]",
            coverPath = null,
            kinds = ",epub,",
            missing = false,
            ratingHalfStars = null,
            readStatus = null,
            seriesId = 7,
            seriesName = "S",
            seriesIndex = id.toDouble(),
            sortTitle = Mappers.sortKey("Vol. $id"),
            searchText = Mappers.searchText("Vol. $id", null, emptyList()),
            cachedAt = 0,
        )

    private fun search(state: ShelfState) = SelectionSearch(LibraryView.Books, "", shelf, entries = true, shelf = state)

    private fun model() = SelectionViewModel(selecting, a.hidden, a.folders, SavedStateHandle()).also { models += it }

    private fun SelectionViewModel.until(ids: Set<Long>) =
        runBlocking { withTimeout(10_000) { selection.first { it.ids.isNotEmpty() } } }.let { assertEquals(ids, it.ids) }

    @Test fun `while a change of the shelf waits, the phone's list is what is selected`() {
        val waiting = search(ShelfState(waiting = true, members = setOf(5L to 1L, 5L to 2L)))
        model().run {
            onSearch(waiting)
            selectAll()
            until(setOf(1, 2))
        }
        model().run {
            onSearch(waiting)
            toggleSeries(7)
            until(setOf(1, 2))
        }
    }

    @Test fun `what is on the shelf by now is asked again`() {
        val vm = model()
        vm.onSearch(search(ShelfState(members = setOf(5L to 1L, 5L to 2L, 5L to 3L))))
        vm.countMatching()
        runBlocking { withTimeout(10_000) { vm.matchCount.first { it == 3 } } }
        vm.needSeries(7)
        runBlocking { withTimeout(10_000) { vm.seriesBooks.first { it[7]?.size == 3 } } }

        // Taken off on the book's page, or by another device.
        fake.json("GET", "/api/v1/library/ids", """{"total":2,"ids":[1,2]}""")
        vm.onSearch(search(ShelfState(members = setOf(5L to 1L, 5L to 2L))))
        vm.selectAll()
        vm.until(setOf(1, 2))
        vm.clear()
        vm.toggleSeries(7)
        vm.until(setOf(1, 2))
    }

    @Test fun `on this phone a shelf's books can be selected too`() =
        runBlocking {
            for (id in 1L..3L) {
                a.db.downloads().upsert(
                    DownloadEntity(1, 7, id * 10, id, "epub", "Vol. $id", null, null, DownloadState.COMPLETE, 1, 1, 0, null, 1, 1),
                )
            }
            val here = shelf.copy(onPhone = true)
            assertEquals(listOf(1L, 2L), selecting.entryBookIds(null, here, LibrarySort.DEFAULT))
            assertEquals(listOf(1L, 2L), selecting.bookIds(null, here, LibrarySort.DEFAULT))
            assertEquals(listOf(1L, 2L), selecting.seriesBooks(null, here, 7))
        }
}
