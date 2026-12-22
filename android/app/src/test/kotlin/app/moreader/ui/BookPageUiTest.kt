package app.moreader.ui

import android.os.Looper
import androidx.compose.foundation.layout.Column
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.SemanticsNodeInteraction
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertTextContains
import androidx.compose.ui.test.getUnclippedBoundsInRoot
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTextReplacement
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.data.model.ItemKind
import app.moreader.data.model.ItemProgress
import app.moreader.data.model.ReadStatus
import app.moreader.data.model.WorkItem
import app.moreader.data.repo.LoadError
import app.moreader.data.sync.Mark
import app.moreader.data.sync.MyRead
import app.moreader.data.sync.MyReview
import app.moreader.data.sync.ReadDraft
import app.moreader.support.detail
import app.moreader.support.string
import app.moreader.support.summary
import app.moreader.ui.detail.BookFile
import app.moreader.ui.detail.DetailTags
import app.moreader.ui.detail.HistoryTags
import app.moreader.ui.detail.PersonalTags
import app.moreader.ui.detail.ReadForm
import app.moreader.ui.detail.WorkDetailScreen
import app.moreader.ui.detail.WorkDetailState
import app.moreader.ui.detail.WorkPersonal
import app.moreader.ui.detail.WorkPersonalActions
import app.moreader.ui.downloads.DownloadTags
import app.moreader.ui.theme.MoreaderTheme
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

@Config(qualifiers = "w411dp-h891dp")
@RunWith(RobolectricTestRunner::class)
class BookPageUiTest {
    @Suppress("DEPRECATION")
    @get:Rule
    val rule = createComposeRule()

    private val log = mutableListOf<String>()
    private val actions =
        WorkPersonalActions(
            onHide = { log += "hide" },
            onUnhide = { log += "unhide" },
            onStatus = { log += "status=${it.wire}" },
            onRating = { log += "rating=$it" },
            onSaveReview = { r, b -> log += "review=$r/$b" },
            onDownload = { log += "download=${it.id}" },
            onRemoveDownload = {},
            onRetryDownload = {},
            onToggleFolder = { _, _ -> },
            onConfirmDownload = {},
            onDismissDownload = {},
            onSaveRead = { id, draft -> log += "read=$id/${draft.status.wire}/${draft.startedOn}/${draft.finishedOn}" },
            onDeleteRead = { log += "delete-read=$it" },
            onDeleteMark = { item, id -> log += "delete-mark=${item.id}/$id" },
            onExportNotes = { log += "export=$it" },
        )

    private val epub = WorkItem(10, 1, ItemKind.Epub, 1, false, 0, null, 300)
    private val book = detail(summary(5, "Dune"), items = listOf(epub))

    private fun show(
        personal: WorkPersonal = WorkPersonal(),
        admin: Boolean = false,
        files: Map<Long, List<BookFile>> = emptyMap(),
        /** With the Journal, as in the app (ADR 0023). */
        journal: Boolean = false,
    ) = rule.setContent {
        MoreaderTheme {
            WorkDetailScreen(
                WorkDetailState(book, false, personal = personal, files = files),
                {},
                onBack = {},
                onRead = {},
                personalActions = actions,
                onOpenInBrowser = if (admin) ({ log += "browser" }) else null,
                onJournal = if (journal) ({ edit -> log += "journal=$edit" }) else null,
            )
        }
    }

    /**
     * A text field in a dialog never lets Robolectric's clock rest, so these tests step the clock by hand once such a
     * dialog is about to open.
     */
    private fun holdClock() {
        rule.mainClock.autoAdvance = false
    }

    /** A new dialog window needs a few turns of the main looper and a few frames to compose and lay out. */
    private fun step() =
        repeat(8) {
            shadowOf(Looper.getMainLooper()).idle()
            rule.mainClock.advanceTimeByFrame()
        }

    private fun SemanticsNodeInteraction.tap() {
        performClick()
        step()
    }

    /** A click that needs no scrolling (a scroll is an animation, which waits for the held clock). */
    private fun SemanticsNodeInteraction.press() {
        performSemanticsAction(SemanticsActions.OnClick)
        step()
    }

    private fun gear() = rule.onNodeWithTag(DetailTags.GEAR).performClick()

    @Test fun `a user's gear has no admin section`() {
        show()
        gear()
        for (text in listOf(R.string.gear_folders, R.string.gear_hide, R.string.gear_notes, R.string.gear_file_details)) {
            rule.onNodeWithText(string(text)).assertIsDisplayed()
        }
        rule.onNodeWithTag(DetailTags.ADMIN_SECTION).assertDoesNotExist()
        rule.onNodeWithTag(DetailTags.OPEN_IN_BROWSER).assertDoesNotExist()
    }

    @Test fun `an admin's gear also opens the book in the browser`() {
        show(admin = true)
        gear()
        rule.onNodeWithTag(DetailTags.ADMIN_SECTION).assertIsDisplayed()
        rule.onNodeWithTag(DetailTags.OPEN_IN_BROWSER).performClick()
        assertEquals(listOf("browser"), log)
    }

    @Test fun `the needs-review badge is for who may identify`() {
        var may by mutableStateOf(false)
        rule.setContent {
            MoreaderTheme {
                WorkDetailScreen(
                    WorkDetailState(book.copy(needsReview = true, canIdentify = may), false),
                    {},
                    onBack = {},
                )
            }
        }
        rule.onNodeWithTag(DetailTags.NEEDS_REVIEW).assertDoesNotExist()
        may = true
        rule.onNodeWithTag(DetailTags.NEEDS_REVIEW).assertIsDisplayed()
    }

    @Test fun `the gear offers identify only with the permission`() {
        var may by mutableStateOf(false)
        rule.setContent {
            MoreaderTheme {
                WorkDetailScreen(
                    WorkDetailState(book.copy(canIdentify = may), false, personal = WorkPersonal()),
                    {},
                    onBack = {},
                    personalActions = actions,
                    onIdentify = { log += "identify" },
                )
            }
        }
        gear()
        rule.onNodeWithTag(DetailTags.FILE_DETAILS).assertIsDisplayed()
        rule.onNodeWithTag(DetailTags.IDENTIFY).assertDoesNotExist()
        may = true
        rule.onNodeWithTag(DetailTags.IDENTIFY).assertIsDisplayed()
        rule.onNodeWithTag(DetailTags.ADMIN_SECTION).assertDoesNotExist()
        rule.onNodeWithTag(DetailTags.IDENTIFY).performClick()
        assertEquals(listOf("identify"), log)
    }

    @Test fun `offline, identify is off with its reason, and the menu tries the server again`() {
        rule.setContent {
            MoreaderTheme {
                WorkDetailScreen(
                    WorkDetailState(book.copy(canIdentify = true), false, error = LoadError.Offline),
                    onRetry = { log += "retry" },
                    onBack = {},
                    onIdentify = { log += "identify" },
                )
            }
        }
        gear()
        rule.onNodeWithTag(DetailTags.IDENTIFY).assertIsNotEnabled()
        rule.onNodeWithText(string(R.string.gear_identify_offline), useUnmergedTree = true).assertIsDisplayed()
        assertEquals(listOf("retry"), log)
    }

    @Test fun `who identified a book is shown when the server says it`() {
        var work by mutableStateOf(book)
        rule.setContent { MoreaderTheme { WorkDetailScreen(WorkDetailState(work, false), {}, onBack = {}) } }
        rule.onNodeWithTag(DetailTags.IDENTIFIED_BY).assertDoesNotExist()
        work = book.copy(identifiedBy = "ana", identifiedAt = 1_800_000_000)
        rule.onNodeWithTag(DetailTags.IDENTIFIED_BY).assertTextContains("ana", substring = true)
        work = book.copy(identifiedAt = 1_800_000_000)
        rule
            .onNodeWithTag(DetailTags.IDENTIFIED_BY)
            .assertTextContains(string(R.string.detail_identified_deleted_user), substring = true)
    }

    @Test fun `a tap on a star rates and offers a review, Skip saves no text`() {
        show()
        rule.onNodeWithContentDescription(string(R.string.detail_not_rated)).performScrollTo()
        holdClock()
        rule.onNodeWithTag(PersonalTags.rating(7)).tap()
        rule.onNodeWithText(string(R.string.personal_review_prompt_title)).assertIsDisplayed()
        rule.onNodeWithTag(PersonalTags.REVIEW_SKIP).tap()
        rule.onNodeWithTag(PersonalTags.REVIEW_TEXT).assertDoesNotExist()
        assertEquals(listOf("rating=7"), log)
    }

    @Test fun `the review written after rating is saved with the rating just given`() {
        show()
        rule.onNodeWithTag(PersonalTags.rating(10)).performScrollTo()
        holdClock()
        rule.onNodeWithTag(PersonalTags.rating(10)).tap()
        rule.onNodeWithTag(PersonalTags.REVIEW_TEXT).performTextInput("Loved it")
        step()
        rule.onNodeWithTag(PersonalTags.REVIEW_SAVE).tap()
        assertEquals(listOf("rating=10", "review=10/Loved it"), log)
    }

    @Test fun `with the journal a tap on a star offers a review, and Skip stays on the page`() {
        show(journal = true)
        rule.onNodeWithTag(PersonalTags.rating(7)).performScrollTo().performClick()
        rule.onNodeWithText(string(R.string.personal_review_prompt_title)).assertIsDisplayed()
        rule.onNodeWithTag(PersonalTags.REVIEW_SKIP).performClick()
        rule.onNodeWithText(string(R.string.personal_review_prompt_title)).assertDoesNotExist()
        assertEquals(listOf("rating=7"), log)
    }

    @Test fun `the offer after rating leads to the editor in the journal`() {
        show(journal = true)
        rule.onNodeWithTag(PersonalTags.rating(10)).performScrollTo().performClick()
        rule.onNodeWithTag(PersonalTags.REVIEW_WRITE).performClick()
        assertEquals(listOf("rating=10", "journal=true"), log)
        rule.onNodeWithText(string(R.string.personal_review_prompt_title)).assertDoesNotExist()
    }

    @Test fun `tapping the current rating asks before clearing it`() {
        show(WorkPersonal(review = MyReview(8, "")))
        rule.onNodeWithTag(PersonalTags.rating(8)).performScrollTo().performClick()
        rule.onNodeWithText(string(R.string.personal_clear_question, "4")).assertIsDisplayed()
        rule.onNodeWithTag(PersonalTags.KEEP).performClick()
        assertEquals(emptyList<String>(), log)
        rule.onNodeWithTag(PersonalTags.rating(8)).performClick()
        rule.onNodeWithTag(PersonalTags.CLEAR).performClick()
        assertEquals(listOf("rating=null"), log)
    }

    @Test fun `an existing review shows under the buttons, is edited by a tap and can be deleted`() {
        show(WorkPersonal(review = MyReview(8, "Sand everywhere.")))
        rule.onNodeWithText("Sand everywhere.").performScrollTo()
        holdClock()
        rule.onNodeWithText("Sand everywhere.").tap()
        rule.onNodeWithText(string(R.string.personal_review_title)).assertIsDisplayed()
        rule.onNodeWithTag(PersonalTags.REVIEW_DELETE).tap()
        assertEquals(listOf("review=8/"), log)
    }

    @Test fun `the status menu shows the current status, and the history edits a read`() {
        // Already "finished", so both date fields are there from the start: a dialog that resizes around a text field
        // never comes to rest under Robolectric.
        show(WorkPersonal(status = ReadStatus.Reading, reads = listOf(MyRead(3, ReadStatus.Finished, "2026-12-01", "2026-12-02"))))
        rule.onNodeWithText(string(R.string.status_reading)).performScrollTo().performClick()
        holdClock()
        step()
        rule.onNodeWithTag(PersonalTags.HISTORY).tap()
        rule.onNodeWithTag(PersonalTags.readEdit(3)).tap()
        rule.onNodeWithTag(HistoryTags.FINISHED).performTextReplacement("2026-12-20")
        step()
        rule.onNodeWithTag(HistoryTags.SAVE).press()
        assertEquals(listOf("read=3/finished/2026-12-01/2026-12-20"), log)
    }

    @Test fun `the read form asks for a finish date and refuses a second open read`() {
        val saved = mutableListOf<ReadDraft>()
        val open = MyRead(3, ReadStatus.Reading, "2026-12-01", null)
        rule.setContent { MoreaderTheme { Column { ReadForm(null, listOf(open), { saved += it }, {}) } } }
        rule.onNodeWithTag(HistoryTags.SAVE).performClick()
        rule.onNodeWithText(string(R.string.history_finish_missing)).assertIsDisplayed()
        rule.onNodeWithTag("history-status-want").performClick()
        rule.onNodeWithTag(HistoryTags.SAVE).performClick()
        rule.onNodeWithText(string(R.string.history_open_exists)).assertIsDisplayed()
        rule.onNodeWithTag("history-status-abandoned").performClick()
        rule.onNodeWithTag(HistoryTags.SAVE).performClick()
        assertEquals(listOf(ReadDraft(ReadStatus.Abandoned)), saved)
    }

    @Test fun `a read is deleted from the history`() {
        show(WorkPersonal(reads = listOf(MyRead(3, ReadStatus.Finished, null, "2026-12-01"))))
        rule.onNodeWithTag(PersonalTags.STATUS).performScrollTo().performClick()
        rule.onNodeWithTag(PersonalTags.HISTORY).performClick()
        rule.onNodeWithTag(PersonalTags.readDelete(3)).performClick()
        assertEquals(listOf("delete-read=3"), log)
    }

    @Test fun `notes of every format are listed, deleted and exported`() {
        val highlight =
            Mark(
                "h1",
                "highlight",
                JsonObject(mapOf("text" to JsonObject(mapOf("highlight" to JsonPrimitive("Fear is the mind-killer"))))),
                "yellow",
                "litany",
                1,
            )
        show(WorkPersonal(marks = mapOf(10L to listOf(highlight))))
        gear()
        rule.onNodeWithTag(PersonalTags.NOTES).performClick()
        rule.onNodeWithText("“Fear is the mind-killer”").assertIsDisplayed()
        rule.onNodeWithText("litany").assertIsDisplayed()
        rule.onNodeWithTag(PersonalTags.markDelete("h1")).performClick()
        rule.onNodeWithTag("notes-export").performClick()
        assertEquals(listOf("delete-mark=10/h1", "export=10"), log)
    }

    @Test fun `Download fetches the format being read, and the arrow offers the others with their sizes`() {
        val audio = WorkItem(11, 1, ItemKind.Audio, 3, false, 0, 7380.0, null)
        val files =
            mapOf(
                10L to listOf(BookFile("Dune.epub", 2_400_000, false)),
                11L to listOf(BookFile("Dune 1.mp3", 300_000_000, false)),
            )
        rule.setContent {
            MoreaderTheme {
                WorkDetailScreen(
                    WorkDetailState(
                        detail(summary(5, "Dune"), items = listOf(epub, audio)),
                        false,
                        progress = mapOf(11L to ItemProgress(10.0, 600.0, null, updatedAt = 50)),
                        personal = WorkPersonal(),
                        files = files,
                    ),
                    {},
                    onBack = {},
                    personalActions = actions,
                )
            }
        }
        // The audiobook is the one being listened to: the main part downloads it.
        rule.onNodeWithTag(DetailTags.DOWNLOAD).performScrollTo().assertTextContains("300 MB", substring = true)
        rule.onNodeWithTag(DetailTags.DOWNLOAD).performClick()
        rule.onNodeWithTag(DetailTags.DOWNLOAD_CHOOSE).performClick()
        rule.onNodeWithText("2.4 MB").assertIsDisplayed()
        rule.onNodeWithTag(DownloadTags.button(10)).performClick()
        assertEquals(listOf("download=11", "download=10"), log)
    }

    @Test fun `file details show paths to admins and file names to others, and the download menu the size`() {
        val files = mapOf(10L to listOf(BookFile("Herbert/Dune.epub", 2_400_000, false)))
        var admin by mutableStateOf(false)
        rule.setContent {
            MoreaderTheme {
                WorkDetailScreen(
                    WorkDetailState(book, false, personal = WorkPersonal(), files = files),
                    {},
                    onBack = {},
                    personalActions = actions,
                    onOpenInBrowser = if (admin) ({}) else null,
                )
            }
        }
        // One format: the button itself downloads it and says how big it is; there is no arrow.
        rule.onNodeWithTag(DetailTags.DOWNLOAD).performScrollTo().assertTextContains("2.4 MB", substring = true)
        rule.onNodeWithTag(DetailTags.DOWNLOAD_CHOOSE).assertDoesNotExist()
        rule.onNodeWithTag(DetailTags.DOWNLOAD).performClick()
        assertEquals(listOf("download=10"), log)

        gear()
        rule.onNodeWithTag(DetailTags.FILE_DETAILS).performClick()
        rule.onNodeWithText("Dune.epub (2.4 MB)").assertIsDisplayed()
        admin = true
        rule.onNodeWithText("Herbert/Dune.epub (2.4 MB)").assertIsDisplayed()
    }

    @Test fun `a long description is folded until Show all`() {
        val long = detail(summary(5, "Dune"), description = (1..40).joinToString("\n") { "Line $it" })
        rule.setContent { MoreaderTheme { WorkDetailScreen(WorkDetailState(long, false), {}, onBack = {}) } }
        rule.onNodeWithText(string(R.string.show_all)).performScrollTo().performClick()
        rule.onNodeWithText(string(R.string.show_less)).performScrollTo().assertIsDisplayed()
    }

    @Test
    @Config(qualifiers = "w320dp-h640dp")
    fun `on a small screen the gear is in the top bar, at the right, and stays there`() {
        show(journal = true)
        val root = rule.onRoot().getUnclippedBoundsInRoot()
        val gear = rule.onNodeWithTag(DetailTags.GEAR).assertIsDisplayed().getUnclippedBoundsInRoot()
        val back = rule.onNodeWithContentDescription(string(R.string.back)).getUnclippedBoundsInRoot()
        val read = rule.onNodeWithTag(DetailTags.read(10)).performScrollTo().getUnclippedBoundsInRoot()
        assertTrue("same line as Back", gear.top < back.bottom && gear.bottom > back.top)
        assertTrue("far right: $gear in $root", gear.right > root.right - 24.dp)
        assertTrue(read.top >= gear.bottom)
        // Scrolled to the button, the gear has not moved.
        assertEquals(gear.top, rule.onNodeWithTag(DetailTags.GEAR).getUnclippedBoundsInRoot().top)
        // The row of buttons is Read, Download and Status now, in at most two lines.
        val status = rule.onNodeWithTag(PersonalTags.STATUS).performScrollTo().getUnclippedBoundsInRoot()
        val first = rule.onNodeWithTag(DetailTags.read(10)).getUnclippedBoundsInRoot()
        assertTrue("$first then $status", status.top - first.top < 70.dp)
    }
}
