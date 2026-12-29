package app.moreader.shelves

import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.viewModelScope
import app.moreader.data.db.CollectionEntity
import app.moreader.data.library.LibraryFilter
import app.moreader.data.repo.LibraryRepository
import app.moreader.data.repo.SelectionRepository
import app.moreader.data.repo.SeriesCache
import app.moreader.data.repo.SeriesRepository
import app.moreader.support.AccountFixture
import app.moreader.support.FakeServer
import app.moreader.ui.common.LocalOffline
import app.moreader.ui.downloads.DownloadPrompt
import app.moreader.ui.downloads.DownloadRequester
import app.moreader.ui.library.LibraryView
import app.moreader.ui.library.Selection
import app.moreader.ui.library.SelectionMenu
import app.moreader.ui.library.SelectionSearch
import app.moreader.ui.library.SelectionTags
import app.moreader.ui.library.SelectionViewModel
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.job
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

/** "Download all" of a shelf (ADR 0036): which books it asks for. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
class ShelfDownloadTest {
    @get:Rule val folder = TemporaryFolder()

    private val fake = FakeServer()
    private lateinit var a: AccountFixture
    private val models = mutableListOf<SelectionViewModel>()
    private var shelf = 0L

    @Before fun setUp() {
        Dispatchers.setMain(Dispatchers.Unconfined)
        fake.start()
        a = AccountFixture(fake, folder.newFolder("files"))
        for (id in 1L..3L) {
            fake.json(
                "GET",
                "/api/v1/works/$id",
                """{"id":$id,"title":"Book $id","authors":[],"locked_fields":[],"created_at":1,"updated_at":1,"items":[""" +
                    """{"id":${id * 10},"library_id":1,"kind":"epub","files_count":1,"missing":false,"added_at":1}]}""",
            )
            fake.json(
                "GET",
                "/api/v1/items/${id * 10}/files",
                """[{"id":$id,"path":"b.epub","size":30000000,"missing":false,"content_type":"application/epub+zip",""" +
                    """"content_url":"/x"}]""",
            )
        }
        // A shelf the server knows.
        shelf = 5
        runBlocking {
            a.db.personal().upsertCollection(
                CollectionEntity(1, shelf, null, "Trip", null, "folder", false, "private", null, null, 0, 1, 1, false),
            )
            a.folders.addWorks(shelf, listOf(3, 1, 2))
        }
    }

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

    private fun model(search: SelectionSearch): SelectionViewModel {
        val library = LibraryRepository(a.session(), a.api, a.db, onUnauthorized = {})
        val series = SeriesRepository(a.api, SeriesCache(a.db.journal(), 1), onUnauthorized = {})
        return SelectionViewModel(
            SelectionRepository(a.api, library, series, a.hidden),
            a.hidden,
            a.folders,
            SavedStateHandle(),
            downloads = DownloadRequester(a.downloads, CoroutineScope(Dispatchers.Default)),
        ).also {
            models += it
            it.onSearch(search)
        }
    }

    private fun search(query: String = "") =
        SelectionSearch(LibraryView.Books, query, LibraryFilter(shelves = setOf(shelf)), entries = true)

    private fun SelectionViewModel.asked(): List<Long> =
        runBlocking {
            downloadShelf(shelf)
            val prompt = withTimeout(10_000) { downloads!!.prompt.first { it is DownloadPrompt.Confirm } }
            (prompt as DownloadPrompt.Confirm).plan.items.map { it.workId }
        }

    @Test fun `one shelf asks for its books in its order`() {
        assertEquals(listOf(3L, 1L, 2L), model(search()).asked())
    }

    @Test fun `a hidden book is not shown and not asked for`() {
        runBlocking { a.hidden.hide(1) }

        assertEquals(listOf(3L, 2L), model(search()).asked())
    }

    @Test fun `a narrowed shelf asks for what is shown, the books of a series card among them`() {
        // What the server lists for the search: a book and the two of a series, and one that is not on this shelf.
        fake.json("GET", "/api/v1/library/ids", """{"total":3,"ids":[2,9,3]}""")

        assertEquals(listOf(3L, 2L), model(search("sea")).asked())
    }

    @get:Rule val rule = createComposeRule()

    private fun menu(offline: Boolean) {
        rule.setContent {
            CompositionLocalProvider(LocalOffline provides offline) {
                SelectionMenu(Selection(), null, false, false, {}, {}, {}, {}, {}, {}, {}, onDownloadAll = {})
            }
        }
        rule.onNodeWithTag(SelectionTags.MENU).performClick()
    }

    @Test fun `without the server it is off`() {
        menu(offline = true)
        rule.onNodeWithTag(SelectionTags.DOWNLOAD_ALL).assertIsNotEnabled()
    }

    @Test fun `with the server it is on`() {
        menu(offline = false)
        rule.onNodeWithTag(SelectionTags.DOWNLOAD_ALL).assertIsEnabled()
    }
}
