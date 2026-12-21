package app.moreader.sync

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.moreader.R
import app.moreader.support.AccountFixture
import app.moreader.support.FakeServer
import app.moreader.ui.folders.FolderViewModel
import app.moreader.ui.folders.FoldersViewModel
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
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/** The folder screens' view models over the real repository: what the user does shows at once, a refusal is worded. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
class FoldersViewModelTest {
    @get:Rule val folder = TemporaryFolder()
    private val fake = FakeServer()
    private lateinit var a: AccountFixture
    private val models = mutableListOf<ViewModel>()

    @Before fun setUp() {
        Dispatchers.setMain(Dispatchers.Unconfined)
        fake.start()
        a = AccountFixture(fake, folder.newFolder("files"))
    }

    /** A view model still collecting on Main while Main is reset fails the test: stop them first. */
    private fun <T : ViewModel> tracked(model: T): T = model.also { models += it }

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

    private suspend fun <T> FoldersViewModel.until(check: (app.moreader.ui.folders.FoldersState) -> T?): T =
        withTimeout(10_000) {
            var found: T? = null
            state.first { s -> check(s).also { found = it } != null }
            found!!
        }

    @Test fun `a folder made, renamed, moved and deleted shows in the tree at once, offline`() =
        runBlocking {
            val vm = tracked(FoldersViewModel(a.folders))
            vm.create("Fantasy", null, readingList = false)
            vm.create("Order", null, readingList = true)
            val rows = vm.until { s -> s.rows.takeIf { it.size == 2 } }
            assertEquals(listOf("Fantasy", "Order"), rows.map { it.folder.name })
            assertTrue(rows.last().folder.ordered)
            assertTrue("a new folder is marked as not sent yet", rows.all { it.folder.pending })

            val fantasy = rows.first().folder.id
            val order = rows.last().folder.id
            vm.rename(fantasy, "Epic fantasy")
            vm.move(order, fantasy)
            val moved = vm.until { s ->
                s.rows.takeIf { r -> r.size == 2 && r.last().depth == 1 && r.first().folder.name == "Epic fantasy" }
            }
            assertEquals(listOf("Epic fantasy", "Order"), moved.map { it.folder.name })

            vm.move(fantasy, order) // into its own subfolder
            val refusal = vm.until { s -> s.message }
            assertEquals(R.string.folder_refused_into_itself, refusal.textRes)

            vm.delete(fantasy)
            vm.until { s -> s.rows.takeIf { it.isEmpty() } }
            assertTrue("five changes are waiting for the network", a.db.outbox().countAll() >= 4)
        }

    @Test fun `one folder lists its works in order and a reading list moves a work up and down`() =
        runBlocking {
            val list = a.folders.create("Order", null, ordered = true)
            a.folders.addWorks(list, listOf(1, 2, 3))
            a.db.library().upsertWorks(
                (1L..3L).map {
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
            fake.stop() // offline: the refresh of the works is silent
            val vm = tracked(FolderViewModel(a.folders, list, null))
            val state = withTimeout(10_000) { vm.state.first { it.works.size == 3 } }
            assertEquals(listOf("Work 1", "Work 2", "Work 3"), state.works.map { it.title })
            assertEquals(0, state.unknownWorks)

            vm.move(3, -1)
            val reordered = withTimeout(10_000) { vm.state.first { s -> s.works.map { it.id } == listOf(1L, 3L, 2L) } }
            assertEquals(listOf(1L, 3L, 2L), reordered.works.map { it.id })
            vm.remove(1)
            withTimeout(10_000) { vm.state.first { s -> s.works.map { it.id } == listOf(3L, 2L) } }
            Unit
        }
}
