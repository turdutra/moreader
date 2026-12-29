package app.moreader.journal

import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.ViewModelStore
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import app.moreader.data.db.ReadEntity
import app.moreader.data.journal.ReviewDraft
import app.moreader.data.journal.WhenRead
import app.moreader.support.AccountFixture
import app.moreader.support.FakeServer
import app.moreader.ui.journal.Editing
import app.moreader.ui.journal.JournalViewModel
import app.moreader.ui.journal.ReadWhen
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.setMain
import kotlinx.coroutines.withTimeout
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/** Nothing typed is lost: a draft is in Room as it is typed, and the editor closes only once it is stored. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
class DraftTest {
    @get:Rule val folder = TemporaryFolder()
    private val fake = FakeServer()
    private lateinit var a: AccountFixture
    private val store = ViewModelStore()

    @Before fun setUp() {
        Dispatchers.setMain(Dispatchers.Unconfined)
        fake.start()
        a = AccountFixture(fake, folder.newFolder("files"))
        runBlocking { a.db.personal().upsertRead(ReadEntity(1, 4, 3, "finished", null, "2026-02-03", null, 1, 1, false)) }
    }

    @After fun tearDown() {
        store.clear()
        Dispatchers.resetMain()
        a.close()
        fake.stop()
    }

    private fun viewModel(
        key: String,
        saved: SavedStateHandle = SavedStateHandle(),
    ) = ViewModelProvider.create(
        store,
        viewModelFactory { initializer { JournalViewModel(a.journal, a.shelf, a.clippings, saved = saved) } },
    )[key, JournalViewModel::class.java]

    private val typed = ReviewDraft(8, "Half a sentence", WhenRead.Keep, 2, 2026)

    private suspend fun JournalViewModel.awaitUi(condition: (app.moreader.ui.journal.JournalUi) -> Boolean) =
        withTimeout(10_000) { state.first { condition(it.ui) } }

    @Test fun `a review being typed survives the process and the tab, and goes once it is saved`() =
        runBlocking {
            val handle = SavedStateHandle()
            val first = viewModel("first", handle)
            val watching = launch(Dispatchers.Default) { first.state.collect {} }
            first.edit(Editing("read-4", 3, needsDate = false))
            first.awaitUi { it.draftReady }
            first.draft(typed)
            withTimeout(10_000) { while (a.journal.reviewDraft(3) == null) kotlinx.coroutines.delay(10) }
            watching.cancel()

            // The process died: a new view model with the same saved state has the editor and the words.
            val second = viewModel("second", handle)
            val again = launch(Dispatchers.Default) { second.state.collect {} }
            second.awaitUi { it.editing?.key == "read-4" && it.draft == typed }

            second.save(3, 8, "Half a sentence")
            second.awaitUi { it.editing == null }
            assertEquals(
                "Half a sentence",
                a.shelf
                    .observeReview(3)
                    .first()!!
                    .body,
            )
            assertNull(a.journal.reviewDraft(3))
            again.cancel()
        }

    @Test fun `saving tapped twice makes one read`() =
        runBlocking {
            val vm = viewModel("vm")
            val watching = launch(Dispatchers.Default) { vm.state.collect {} }
            vm.edit(Editing("work-5", 5, needsDate = true))
            vm.awaitUi { it.draftReady }
            repeat(2) { vm.save(5, 8, "Good", ReadWhen(2020, 3)) }
            vm.awaitUi { it.editing == null }
            withTimeout(10_000) {
                while (a.db
                        .personal()
                        .readsOf(1, 5)
                        .isEmpty()
                ) {
                    kotlinx.coroutines.delay(10)
                }
            }
            assertEquals(
                1,
                a.db
                    .personal()
                    .readsOf(1, 5)
                    .size,
            )
            watching.cancel()
        }

    @Test fun `a resync keeps drafts, cancelling and signing out drop them`() =
        runBlocking {
            a.journal.keepReviewDraft(3, typed)
            a.journal.keepNoteDraft("c1", "a note")
            a.db.personal().wipeMirrors(1)
            assertEquals(typed, a.journal.reviewDraft(3))
            assertEquals("a note", a.journal.noteDraft("c1"))

            val vm = viewModel("vm")
            val watching = launch(Dispatchers.Default) { vm.state.collect {} }
            vm.edit(Editing("read-4", 3, needsDate = false))
            vm.awaitUi { it.draftReady && it.draft == typed }
            vm.cancelEdit()
            withTimeout(10_000) { while (a.journal.reviewDraft(3) != null) kotlinx.coroutines.delay(10) }
            watching.cancel()

            a.db.journal().deleteAllCache(1)
            assertNull(a.journal.noteDraft("c1"))
        }
}
