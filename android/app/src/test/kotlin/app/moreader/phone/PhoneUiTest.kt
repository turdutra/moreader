package app.moreader.phone

import android.app.Application
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsOff
import androidx.compose.ui.test.assertIsOn
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import app.moreader.R
import app.moreader.data.db.PhoneBookEntity
import app.moreader.data.download.DownloadSettings
import app.moreader.data.phone.Media3AudioTags
import app.moreader.data.phone.PhoneBooks
import app.moreader.data.phone.PhoneIds
import app.moreader.data.phone.PhoneImporter
import app.moreader.support.AccountFixture
import app.moreader.support.FakeServer
import app.moreader.support.PhoneFixtures
import app.moreader.support.await
import app.moreader.support.string
import app.moreader.support.waitForText
import app.moreader.ui.downloads.DownloadsActions
import app.moreader.ui.downloads.DownloadsScreen
import app.moreader.ui.downloads.DownloadsState
import app.moreader.ui.downloads.DownloadsTags
import app.moreader.ui.downloads.FinishedDownloadsHost
import app.moreader.ui.downloads.FinishedTags
import app.moreader.ui.phone.AddBooksMenu
import app.moreader.ui.phone.PhoneTags
import app.moreader.ui.phone.SignOutDialog
import app.moreader.ui.phone.SignOutTags
import app.moreader.ui.theme.MoreaderTheme
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** The screens of books from the phone: the Downloads row, after finishing, and signing out. */
@RunWith(RobolectricTestRunner::class)
@Config(application = Application::class, qualifiers = "w411dp-h891dp")
class PhoneUiTest {
    @Suppress("DEPRECATION")
    @get:Rule
    val rule = createComposeRule()

    @get:Rule val folder = TemporaryFolder()
    private val fake = FakeServer()
    private lateinit var a: AccountFixture
    private lateinit var books: PhoneBooks
    private lateinit var row: PhoneBookEntity

    @Before fun setUp() {
        fake.start()
        a = AccountFixture(fake, folder.newFolder("files"))
        books = PhoneBooks(a.filesDir, a.db, Media3AudioTags(a.context))
        row = runBlocking { books.import(listOf(PhoneFixtures.source("book.epub")), 0, 0, false).added.single() }
    }

    @After fun tearDown() {
        a.close()
        fake.stop()
    }

    private val itemId get() = PhoneIds.itemId(row.id)

    @Test fun `a phone book's row looks it up, marks it finished and asks before removing it`() {
        val calls = mutableListOf<String>()
        val download =
            app.moreader.data.db.DownloadEntity(
                0,
                0,
                itemId,
                itemId,
                "epub",
                row.title,
                null,
                null,
                "complete",
                row.bytes,
                row.bytes,
                0,
                null,
                1,
                1,
            )
        rule.setContent {
            MoreaderTheme {
                DownloadsScreen(
                    DownloadsState(items = listOf(download), phoneBooks = mapOf(itemId to row)),
                    coverUrl = { null },
                    actions =
                        DownloadsActions(
                            onWifiOnly = {},
                            onLimitGb = {},
                            onComicWidth = {},
                            onDelete = { calls += "delete $it" },
                            onDeleteAll = {},
                            onRetry = {},
                            onCheck = {},
                            onOpen = { calls += "open ${it.itemId}" },
                            onSort = {},
                            onAfterFinish = {},
                            onRemoveFinished = {},
                            onPhoneFinished = { id, value -> calls += "finished $id $value" },
                            onLookUp = { calls += "look up $it" },
                        ),
                )
            }
        }

        rule.onNodeWithText(row.title).assertIsDisplayed()
        rule.onNodeWithTag(DownloadsTags.phoneMenu(itemId)).performClick()
        rule.onNodeWithText(string(R.string.phone_look_up)).performClick()
        rule.onNodeWithTag(DownloadsTags.phoneMenu(itemId)).performClick()
        rule.onNodeWithTag(DownloadsTags.finished(itemId)).performClick()
        rule.onNodeWithTag(DownloadsTags.delete(itemId)).performClick()
        rule.onNodeWithText(string(R.string.phone_remove_body, row.title)).assertIsDisplayed()
        rule.onNodeWithTag(DownloadsTags.PHONE_REMOVE_CONFIRM).performClick()

        assertEquals(listOf("look up $itemId", "finished $itemId true", "delete $itemId"), calls)
    }

    @Test fun `marking it finished asks, and Remove deletes the copy`() {
        val finished =
            app.moreader.data.download
                .FinishedDownloads(a.downloads, { a.settings.afterFinish }, {}, phone = books)
        rule.setContent { MoreaderTheme { FinishedDownloadsHost(finished) } }

        runBlocking { finished.onPhoneBookFinished(itemId, true) }
        rule.waitForText(string(R.string.phone_remove_title))
        rule.onNodeWithTag(FinishedTags.REMOVE).performClick()

        rule.await { runBlocking { books.get(itemId) == null } }
    }

    @Test fun `signing out says the phone books stay and can remove them`() {
        var removed: Boolean? = null
        rule.setContent { MoreaderTheme { SignOutDialog(books, onSignOut = { removed = it }, onDismiss = {}) } }

        rule.waitForText(string(R.string.sign_out_title))
        rule.onNodeWithTag(SignOutTags.REMOVE_BOOKS).performClick()
        rule.onNodeWithTag(SignOutTags.CONFIRM).performClick()

        assertEquals(true, removed)
    }

    @Test fun `with no phone books signing out does not ask`() {
        runBlocking { books.deleteAll() }
        var removed: Boolean? = null
        rule.setContent { MoreaderTheme { SignOutDialog(books, onSignOut = { removed = it }, onDismiss = {}) } }

        rule.await { removed == false }
    }

    @Test fun `the Downloads menu adds books and turns the server check off`() {
        val scope = CoroutineScope(SupervisorJob())
        val importer = PhoneImporter(scope, books, { DownloadSettings() }, { 0 }, { null }, { null })
        var check by mutableStateOf(true)
        rule.setContent { MoreaderTheme { AddBooksMenu(importer, check) { check = it } } }

        rule.onNodeWithTag(PhoneTags.MENU).performClick()
        rule.onNodeWithText(string(R.string.phone_add)).assertIsDisplayed()
        rule.onNodeWithTag(PhoneTags.CHECK).assertIsOn().performClick()

        rule.onNodeWithTag(PhoneTags.CHECK).assertIsOff()
        scope.cancel()
    }
}
