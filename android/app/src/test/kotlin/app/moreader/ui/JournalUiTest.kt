package app.moreader.ui

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import app.moreader.R
import app.moreader.data.journal.Clipping
import app.moreader.data.journal.JournalBook
import app.moreader.data.journal.JournalData
import app.moreader.data.journal.JournalRead
import app.moreader.data.journal.buildJournal
import app.moreader.data.model.ClippingKind
import app.moreader.data.model.ItemKind
import app.moreader.data.model.ReadStatus
import app.moreader.data.sync.MyReview
import app.moreader.support.string
import app.moreader.ui.journal.Editing
import app.moreader.ui.journal.JournalActions
import app.moreader.ui.journal.JournalScreen
import app.moreader.ui.journal.JournalState
import app.moreader.ui.journal.JournalTags
import app.moreader.ui.journal.JournalTarget
import app.moreader.ui.journal.JournalUi
import app.moreader.ui.journal.JournalView
import app.moreader.ui.journal.ReadWhen
import app.moreader.ui.theme.MoreaderTheme
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@Config(qualifiers = "w411dp-h891dp")
@RunWith(RobolectricTestRunner::class)
class JournalUiTest {
    // The v2 rule queues coroutine work instead of running it at once; these tests rely on the v1 behaviour.
    @Suppress("DEPRECATION")
    @get:Rule
    val rule = createComposeRule()

    private val books = (1L..30L).associateWith { JournalBook(it, "Book $it") }
    private val reads =
        books.keys.map {
            JournalRead(it, it, ReadStatus.Finished, finishedOn = "2025-%02d-10".format(1 + (it % 12).toInt()))
        }
    private val quote =
        Clipping(
            "c1",
            3,
            31,
            ItemKind.Epub,
            ClippingKind.Quote,
            "All that is gold",
            "a note",
            null,
            null,
            null,
            null,
            null,
            1,
        )

    private fun state(
        view: JournalView = JournalView.Timeline,
        editing: Editing? = null,
        clippings: List<Clipping> = listOf(quote),
        reviews: Map<Long, MyReview> = mapOf(2L to MyReview(8, "Loved it")),
    ) = JournalState(
        ui = JournalUi(view = view, editing = editing, draftReady = editing != null),
        data = JournalData(buildJournal(reads, reviews, books::getValue), clippings, books),
        year = 2025,
    )

    private val edited = mutableListOf<Editing>()
    private val saved = mutableListOf<Triple<Long, String, ReadWhen?>>()
    private val opened = mutableListOf<String>()
    private val expanded = mutableListOf<String>()

    private val actions =
        JournalActions(
            onEdit = { edited += it },
            onExpand = { expanded += it },
            onSave = { work, _, body, readWhen -> saved += Triple(work, body, readWhen) },
            onOpenClipping = { opened += it.id },
        )

    private fun show(
        state: JournalState,
        target: JournalTarget? = null,
    ) = rule.setContent {
        var shown by remember { mutableStateOf(state) }
        val typing = actions.copy(onDraft = { shown = shown.copy(ui = shown.ui.copy(draft = it)) })
        MoreaderTheme { JournalScreen(shown, typing, target = target) }
    }

    @Test fun `a link scrolls to its entry, marks it and opens it up`() {
        // Book 1 is filed in February 2025, near the bottom of thirty entries.
        show(state(), JournalTarget(workId = 1))
        rule.waitForIdle()
        rule.onNodeWithTag(JournalTags.entry("read-1")).assertIsDisplayed()
        assertEquals(listOf("read-1"), expanded)
        assertEquals(emptyList<Editing>(), edited)
    }

    @Test fun `write a review from a link opens the editor of the entry`() {
        show(state(), JournalTarget(workId = 1, edit = true))
        rule.waitForIdle()
        assertEquals(listOf(Editing("read-1", 1, needsDate = false)), edited)
    }

    @Test fun `a book never read asks when it was read`() {
        show(state(editing = Editing("work-99", 99, needsDate = true)))
        rule.onNodeWithText(string(R.string.journal_when)).assertIsDisplayed()
        rule.onNodeWithTag(JournalTags.EDITOR_BODY).performTextInput("Years ago")
        rule.onNodeWithTag(JournalTags.WHEN_UNKNOWN).performClick()
        rule.onNodeWithTag(JournalTags.SAVE).performScrollTo().performClick()
        assertEquals(listOf(Triple(99L, "Years ago", ReadWhen(null, null) as ReadWhen?)), saved)
    }

    @Test fun `a clipping opens its place from the wall`() {
        show(state(view = JournalView.Clippings))
        rule.onNodeWithText("“All that is gold”").assertIsDisplayed()
        rule.onNodeWithText("Book 3").assertIsDisplayed()
        rule.onNodeWithTag(JournalTags.clipping("c1")).performClick()
        assertEquals(listOf("c1"), opened)
        rule.onNodeWithTag(JournalTags.view(JournalView.Clippings)).assertIsSelected()
    }

    @Test fun `an empty wall says how to fill it`() {
        show(state(view = JournalView.Clippings, clippings = emptyList()))
        rule.onNodeWithText(string(R.string.journal_clippings_empty)).assertIsDisplayed()
    }

    @Test fun `cancelling typed words asks first`() {
        var cancelled = 0
        val editing = state(editing = Editing("work-99", 99, needsDate = true))
        rule.setContent {
            var shown by remember { mutableStateOf(editing) }
            MoreaderTheme {
                JournalScreen(
                    shown,
                    actions.copy(onDraft = { shown = shown.copy(ui = shown.ui.copy(draft = it)) }, onCancelEdit = { cancelled++ }),
                )
            }
        }
        rule.onNodeWithTag(JournalTags.EDITOR_BODY).performTextInput("words")
        rule.onNodeWithText(string(R.string.cancel)).performScrollTo().performClick()
        rule.onNodeWithText(string(R.string.draft_discard_title)).assertIsDisplayed()
        rule.onNodeWithTag("draft-keep").performClick()
        assertEquals(0, cancelled)
        rule.onNodeWithText(string(R.string.cancel)).performScrollTo().performClick()
        rule.onNodeWithTag("draft-discard").performClick()
        assertEquals(1, cancelled)
    }
}
