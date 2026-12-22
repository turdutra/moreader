package app.moreader.ui

import android.app.Application
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.lifecycle.ViewModelStore
import androidx.lifecycle.ViewModelStoreOwner
import androidx.lifecycle.viewmodel.compose.LocalViewModelStoreOwner
import androidx.test.core.app.ApplicationProvider
import app.moreader.R
import app.moreader.data.db.DownloadEntity
import app.moreader.data.download.AfterFinish
import app.moreader.data.download.DownloadSettings
import app.moreader.data.download.DownloadSort
import app.moreader.data.download.DownloadState
import app.moreader.data.download.OpenBooks
import app.moreader.data.model.ReadStatus
import app.moreader.support.AccountFixture
import app.moreader.support.FakeBooks
import app.moreader.support.FakeServer
import app.moreader.support.PlainTestApplication
import app.moreader.support.await
import app.moreader.support.string
import app.moreader.support.waitForText
import app.moreader.ui.downloads.DownloadSettingsActions
import app.moreader.ui.downloads.DownloadSettingsCard
import app.moreader.ui.downloads.DownloadsActions
import app.moreader.ui.downloads.DownloadsScreen
import app.moreader.ui.downloads.DownloadsState
import app.moreader.ui.downloads.DownloadsTags
import app.moreader.ui.downloads.DownloadsTopActions
import app.moreader.ui.downloads.FinishedDownloadsHost
import app.moreader.ui.downloads.FinishedTags
import app.moreader.ui.downloads.StorageScreen
import app.moreader.ui.downloads.TrackOpenBook
import app.moreader.ui.theme.MoreaderTheme
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** The storage part of the Downloads screen, and the dialog and snackbar after finishing a book. */
@RunWith(RobolectricTestRunner::class)
@Config(application = PlainTestApplication::class, qualifiers = "w411dp-h891dp")
class StorageUiTest {
    @Suppress("DEPRECATION")
    @get:Rule
    val rule = createComposeRule()

    @get:Rule val folder = TemporaryFolder()
    private val fake = FakeServer()
    private val books = FakeBooks(fake)
    private lateinit var a: AccountFixture

    @Before fun setUp() {
        fake.start()
        a = AccountFixture(fake, folder.newFolder("files"))
        books.add(1)
        runBlocking {
            a.downloads.enqueue(a.downloads.plan(listOf(1)))
            a.downloads.run(101)
        }
    }

    @After fun tearDown() {
        a.close()
        fake.stop()
    }

    private val calls = mutableListOf<String>()
    private val actions =
        DownloadsActions(
            onDelete = {},
            onRetry = {},
            onOpen = {},
            onSort = { calls += "sort=${it.key}" },
        )

    private fun row(
        item: Long,
        work: Long,
        bytes: Long,
        state: String = DownloadState.COMPLETE,
        batch: Long = 0,
        runner: String = "work",
    ) = DownloadEntity(1, 7, item, work, "epub", "Book $item", null, null, state, bytes, bytes, 0, null, item, 0, batch, 0, runner)

    private fun show(state: DownloadsState) {
        rule.setContent {
            MoreaderTheme {
                Column {
                    Row {
                        DownloadsTopActions(
                            state,
                            onCheck = { calls += "check" },
                            onRemoveFinished = { calls += "removeFinished" },
                            onRemoveAll = { calls += "deleteAll" },
                        )
                    }
                    val noSettings = DownloadSettingsActions({}, {}, {}, {}, {})
                    StorageScreen(state, { null }, actions, noSettings, onOpenBooks = {}, modifier = Modifier.weight(1f))
                    DownloadsScreen(state, { null }, actions, Modifier.weight(1f))
                }
            }
        }
    }

    @Test fun `the storage used is shown against the limit`() {
        show(DownloadsState(listOf(row(1, 1, 400_000_000)), DownloadSettings(limitBytes = 1_000_000_000), 400_000_000))
        rule.onNodeWithText(string(R.string.downloads_storage_limited, "400 MB", "1.0 GB")).assertIsDisplayed()
        rule.onNodeWithTag(DownloadsTags.BAR).assertIsDisplayed()
    }

    @Test fun `remove finished books says what it frees and waits for the confirmation`() {
        // the queued second format of work 1 is not part of it
        val items = listOf(row(1, 1, 12_000_000), row(2, 2, 5_000_000), row(3, 1, 7_000_000, DownloadState.QUEUED))
        show(DownloadsState(items, DownloadSettings(), 24_000_000, finishedWorks = setOf(1)))
        rule.onNodeWithTag(DownloadsTags.MORE).performClick()
        rule.onNodeWithTag(DownloadsTags.REMOVE_FINISHED).performClick()
        val body =
            ApplicationProvider
                .getApplicationContext<Application>()
                .resources
                .getQuantityString(R.plurals.downloads_remove_finished_body, 1, 1, "12.0 MB")
        rule.onNodeWithText(body).assertIsDisplayed()
        assertEquals(emptyList<String>(), calls)
        rule.onNodeWithTag(DownloadsTags.REMOVE_FINISHED_CONFIRM).performClick()
        assertEquals(listOf("removeFinished"), calls)
    }

    @Test fun `with nothing finished the entry is off, and the list can be sorted`() {
        show(DownloadsState(listOf(row(1, 1, 10)), DownloadSettings(), 10))
        rule.onNodeWithTag(DownloadsTags.SORT).performClick()
        rule.onNodeWithText(string(R.string.downloads_sort_size)).performClick()
        rule.onNodeWithTag(DownloadsTags.MORE).performClick()
        rule.onNodeWithTag(DownloadsTags.REMOVE_FINISHED).assertIsNotEnabled()
        assertEquals(listOf("sort=${DownloadSort.Size.key}"), calls)
    }

    @Test fun `the setting after finishing a book is chosen from three`() {
        val settings =
            DownloadSettingsActions({}, {}, {}, onAfterFinish = { calls += "after=${it.key}" }, onCheckPhoneBooks = {})
        rule.setContent { MoreaderTheme { DownloadSettingsCard(DownloadSettings(), settings) } }
        rule.onNodeWithTag(DownloadsTags.AFTER_FINISH).performClick()
        rule.onNodeWithText(string(R.string.downloads_after_finish_remove)).performClick()
        assertEquals(listOf("after=${AfterFinish.Remove.key}"), calls)
    }

    @Test fun `items of a request that wait their turn say so`() {
        val items =
            listOf(
                row(1, 1, 0, DownloadState.RUNNING, batch = 3),
                row(2, 2, 0, DownloadState.QUEUED, batch = 3, runner = ""),
            )
        show(DownloadsState(items, DownloadSettings()))
        rule.onNodeWithText(string(R.string.download_waiting_turn)).assertIsDisplayed()
    }

    @Test fun `a reader's route holds its book until it leaves the back stack`() {
        val openBooks = OpenBooks()
        val route =
            object : ViewModelStoreOwner {
                override val viewModelStore = ViewModelStore()
            }
        rule.setContent { CompositionLocalProvider(LocalViewModelStoreOwner provides route) { TrackOpenBook(openBooks, 101) } }
        rule.waitForIdle()
        assertTrue(openBooks.isOpen(101))
        rule.runOnUiThread { route.viewModelStore.clear() } // what popping the route does
        assertFalse(openBooks.isOpen(101))
    }

    private fun host() {
        rule.setContent { MoreaderTheme { FinishedDownloadsHost(a.finished) } }
    }

    private fun finish() = runBlocking { a.shelf.setStatus(1, ReadStatus.Finished) }

    private fun downloaded() = runBlocking { a.downloads.bookFile(101) }

    /** The row goes last: with it gone the removal has finished with the database. */
    private fun gone() = runBlocking { a.db.downloads().get(1, 7, 101) == null }

    @Test fun `the question removes on Remove, with don't ask again`() {
        host()
        finish()
        rule.waitForText(string(R.string.finished_ask_title))
        rule.onNodeWithTag(FinishedTags.DONT_ASK).performClick()
        rule.onNodeWithTag(FinishedTags.REMOVE).performClick()
        rule.await { gone() }
        assertEquals(AfterFinish.Remove, a.settings.afterFinish)
    }

    @Test fun `undo on the snackbar keeps the files`() {
        a.settings = a.settings.copy(afterFinish = AfterFinish.Remove)
        host()
        finish()
        rule.waitForText(string(R.string.finished_removed, "Work 1"))
        rule.onNodeWithText(string(R.string.finished_undo)).performClick()
        rule.await {
            a.finished.undo.value
                .isEmpty()
        }
        assertNotNull(downloaded())
    }

    @Test fun `dismissing the snackbar removes the files`() {
        a.settings = a.settings.copy(afterFinish = AfterFinish.Remove)
        host()
        finish()
        rule.waitForText(string(R.string.finished_removed, "Work 1"))
        rule.onNodeWithContentDescription("Dismiss").performClick()
        rule.await { gone() }
    }
}
