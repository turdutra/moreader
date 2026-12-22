package app.moreader.ui

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.assertHasClickAction
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextInput
import androidx.test.core.app.ApplicationProvider
import app.moreader.R
import app.moreader.data.api.JournalSummaryDto
import app.moreader.data.journal.ClippedText
import app.moreader.data.journal.Clipping
import app.moreader.data.journal.DatePrecision
import app.moreader.data.journal.FinishForm
import app.moreader.data.journal.FinishMode
import app.moreader.data.journal.JournalBook
import app.moreader.data.journal.JournalData
import app.moreader.data.journal.JournalFilter
import app.moreader.data.journal.JournalRead
import app.moreader.data.journal.buildJournal
import app.moreader.data.journal.finishForm
import app.moreader.data.model.ClippingKind
import app.moreader.data.model.ItemKind
import app.moreader.data.model.ReadStatus
import app.moreader.data.sync.MyReview
import app.moreader.support.string
import app.moreader.ui.clippings.ClippingPicture
import app.moreader.ui.journal.BookClippingsScreen
import app.moreader.ui.journal.ClippingImageLoader
import app.moreader.ui.journal.Editing
import app.moreader.ui.journal.FinishDatesContent
import app.moreader.ui.journal.JournalActions
import app.moreader.ui.journal.JournalScreen
import app.moreader.ui.journal.JournalState
import app.moreader.ui.journal.JournalTags
import app.moreader.ui.journal.JournalTarget
import app.moreader.ui.journal.JournalUi
import app.moreader.ui.journal.ReadWhen
import app.moreader.ui.theme.MoreaderTheme
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.time.LocalDate

@Config(qualifiers = "en-rUS-w411dp-h891dp")
@RunWith(RobolectricTestRunner::class)
class JournalUiTest {
    // The v2 rule queues coroutine work instead of running it at once; these tests rely on the v1 behaviour.
    @Suppress("DEPRECATION")
    @get:Rule
    val rule = createComposeRule()

    private val context: android.content.Context = ApplicationProvider.getApplicationContext()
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
        editing: Editing? = null,
        clippings: List<Clipping> = listOf(quote),
        reviews: Map<Long, MyReview> = mapOf(2L to MyReview(8, "Loved it")),
    ) = JournalState(
        ui = JournalUi(editing = editing, draftReady = editing != null),
        data =
            JournalData(
                buildJournal(
                    reads,
                    reviews,
                    { books[it] ?: JournalBook(it, "") },
                    clippings.map { ClippedText(it.workId, it.quote, it.note, it.id, it.createdAt) },
                ),
                clippings,
                books,
            ),
        year = 2025,
    )

    private val edited = mutableListOf<Editing>()
    private val saved = mutableListOf<Triple<Long, String, ReadWhen?>>()
    private val opened = mutableListOf<String>()
    private val expanded = mutableListOf<String>()
    private val pages = mutableListOf<Pair<Long, String?>>()

    private val actions =
        JournalActions(
            onEdit = { edited += it },
            onExpand = { expanded += it },
            onSave = { work, _, body, readWhen -> saved += Triple(work, body, readWhen) },
            onOpenClipping = { opened += it.id },
            onOpenClippings = { work, clipping -> pages += work to clipping },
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

    private fun showBook(
        clippings: List<Clipping> = listOf(quote),
        workId: Long? = 3,
        clippingId: String? = null,
        ui: JournalUi = JournalUi(),
        load: ClippingImageLoader = { _, _, _ -> ClippingPicture.Unavailable },
    ) = rule.setContent {
        var shown by remember { mutableStateOf(state(clippings = clippings).copy(ui = ui)) }
        val choosing =
            actions.copy(
                onClippingKind = { shown = shown.copy(ui = shown.ui.copy(clippingKind = it)) },
                onClippingOrder = { shown = shown.copy(ui = shown.ui.copy(clippingOrder = it)) },
                onDelete = { deleted += it },
                onEditNote = { noted += it },
            )
        MoreaderTheme { BookClippingsScreen(shown, choosing, workId, clippingId = clippingId, loadImage = load) }
    }

    private val deleted = mutableListOf<String>()
    private val noted = mutableListOf<String>()

    @Test fun `a card says how many clippings the book has and opens its page`() {
        show(state(clippings = listOf(quote, quote.copy(id = "c2", createdAt = 2))), JournalTarget(workId = 3))
        rule.waitForIdle()
        rule.onNodeWithTag(JournalTags.clippingsRow("read-3")).performClick()
        assertEquals(listOf(3L to null as String?), pages)
    }

    @Test fun `a book with only a clipping has a card dated by it`() {
        // 10 March 2030: newer than every read.
        val new = quote.copy(id = "new", workId = 77, createdAt = 1_899_331_200)
        show(state(clippings = listOf(new)))
        rule.onNodeWithTag(JournalTags.entry("work-77")).assertIsDisplayed()
        rule.onNodeWithTag(JournalTags.clippingsRow("work-77")).performClick()
        assertEquals(listOf(77L to null as String?), pages)
    }

    @Test fun `a search says which clipping matched and opens the page at it`() {
        val found = state().let { it.copy(ui = it.ui.copy(filter = JournalFilter(query = "gold"))) }
        show(found)
        rule.onNodeWithTag(JournalTags.matched("read-3")).performClick()
        assertEquals(listOf(3L to "c1" as String?), pages)
    }

    @Test fun `a book's page opens its place, edits the note and deletes`() {
        showBook()
        rule.onNodeWithText("“All that is gold”").assertIsDisplayed()
        rule.onNodeWithText("a note").assertIsDisplayed()
        rule.onNodeWithTag(JournalTags.openInBook("c1")).performClick()
        rule.onNodeWithTag(JournalTags.clippingMenu("c1")).performClick()
        rule.onNodeWithText(string(R.string.clipping_edit_note)).performClick()
        rule.onNodeWithTag(JournalTags.clippingMenu("c1")).performClick()
        rule.onNodeWithText(string(R.string.clipping_delete)).performClick()
        rule.onNodeWithText(string(R.string.clipping_delete)).performClick()
        assertEquals(listOf("c1"), opened)
        assertEquals(listOf("c1"), noted)
        assertEquals(listOf("c1"), deleted)
    }

    @Test fun `a book's page narrows by kind`() {
        val moment = quote.copy(id = "m1", kind = ClippingKind.Moment, quote = null, note = null, positionS = 65.0)
        showBook(listOf(quote, moment))
        rule.onNodeWithTag(JournalTags.BOOK_CLIPPINGS_KIND).performClick()
        rule.onNodeWithText(string(R.string.journal_kind_moments)).performClick()
        rule.onNodeWithTag(JournalTags.clipping("m1")).assertIsDisplayed()
        rule.onNodeWithTag(JournalTags.clipping("c1")).assertDoesNotExist()
    }

    @Test fun `a link to one clipping finds its book and marks it`() {
        val others = (1..20).map { quote.copy(id = "n$it", createdAt = 100L + it) }
        showBook(others + quote, workId = null, clippingId = "c1")
        rule.waitForIdle()
        rule.onNodeWithText("Book 3").assertIsDisplayed()
        rule.onNodeWithTag(JournalTags.clipping("c1")).assertIsDisplayed()
    }

    @Test fun `a book's page without clippings says how to make one`() {
        showBook(emptyList())
        rule.onNodeWithText(string(R.string.journal_clippings_empty)).assertIsDisplayed()
    }

    private fun showSeries(
        comic: Boolean,
        clippingId: String? = null,
    ) = rule.setContent {
        val shelf =
            mapOf(
                1L to JournalBook(1, "Volume one", seriesId = 9, seriesIndex = 1.0, comic = comic),
                2L to JournalBook(2, "Volume two", seriesId = 9, seriesIndex = 2.0, comic = comic),
            )
        val marks = listOf(quote.copy(id = "v1", workId = 1), quote.copy(id = "v2", workId = 2))
        val data = JournalData(buildJournal(emptyList(), emptyMap(), { shelf.getValue(it) }), marks, shelf)
        MoreaderTheme { BookClippingsScreen(state().copy(data = data), actions, 2, clippingId = clippingId) }
    }

    @Test fun `a book opens on itself and can show the whole series`() {
        showSeries(comic = false)
        rule.onNodeWithTag(JournalTags.clipping("v1")).assertDoesNotExist()
        rule.onNodeWithTag(JournalTags.wholeSeries(true)).performClick()
        rule.onNodeWithTag(JournalTags.clipping("v1")).assertIsDisplayed()
        rule.onNodeWithText("Volume one").assertIsDisplayed()
        rule.onNodeWithTag(JournalTags.BOOK_CLIPPINGS_ORDER).assertDoesNotExist()
    }

    @Test fun `a comic opens on the whole series, at the linked clipping`() {
        showSeries(comic = true, clippingId = "v2")
        rule.waitForIdle()
        rule.onNodeWithTag(JournalTags.clipping("v2")).assertIsDisplayed()
        rule.onNodeWithTag(JournalTags.wholeSeries(false)).performClick()
        rule.onNodeWithTag(JournalTags.clipping("v1")).assertDoesNotExist()
        rule.onNodeWithTag(JournalTags.clipping("v2")).assertIsDisplayed()
    }

    @Test fun `the whole series is headed by its name, and a volume's heading opens it or says it is gone`() {
        val books = mutableListOf<Long>()
        rule.setContent {
            val shelf =
                mapOf(
                    1L to JournalBook(1, "Volume one", seriesId = 9, seriesName = "The saga", seriesIndex = 1.0, gone = true),
                    2L to JournalBook(2, "Volume two", seriesId = 9, seriesName = "The saga", seriesIndex = 2.0),
                )
            val marks = listOf(quote.copy(id = "v1", workId = 1), quote.copy(id = "v2", workId = 2))
            val data = JournalData(buildJournal(emptyList(), emptyMap(), { shelf.getValue(it) }), marks, shelf)
            MoreaderTheme { BookClippingsScreen(state().copy(data = data), actions.copy(onOpenBook = { books += it }), 2) }
        }
        rule.onNodeWithTag(JournalTags.wholeSeries(true)).performClick()
        rule.onNodeWithText("The saga").assertIsDisplayed()
        rule.onNodeWithText(string(R.string.book_gone)).assertIsDisplayed()
        rule.onNodeWithTag(JournalTags.volume(1)).performClick()
        rule.onNodeWithTag(JournalTags.LIST).performScrollToNode(hasTestTag(JournalTags.volume(2)))
        rule.onNodeWithTag(JournalTags.volume(2)).performClick()
        assertEquals(listOf(2L), books)
    }

    @Test fun `a link far down the whole series is scrolled to`() {
        rule.setContent {
            val shelf =
                mapOf(
                    1L to JournalBook(1, "Volume one", seriesId = 9, seriesIndex = 1.0, comic = true),
                    2L to JournalBook(2, "Volume two", seriesId = 9, seriesIndex = 2.0, comic = true),
                )
            val marks = (1..60).map { quote.copy(id = "a$it", workId = 1, createdAt = it.toLong()) } +
                quote.copy(id = "far", workId = 2)
            val data = JournalData(buildJournal(emptyList(), emptyMap(), { shelf.getValue(it) }), marks, shelf)
            MoreaderTheme { BookClippingsScreen(state().copy(data = data), actions, 2, clippingId = "far") }
        }
        rule.waitForIdle()
        rule.onNodeWithTag(JournalTags.clipping("far")).assertIsDisplayed()
    }

    @Test fun `a book in no series has no switch, and its page is searched`() {
        showBook(listOf(quote, quote.copy(id = "c2", quote = "Nothing alike", note = null)))
        rule.onNodeWithTag(JournalTags.wholeSeries(true)).assertDoesNotExist()
        rule.onNodeWithTag(JournalTags.BOOK_CLIPPINGS_SEARCH).performTextInput("gold")
        rule.onNodeWithTag(JournalTags.clipping("c1")).assertIsDisplayed()
        rule.onNodeWithTag(JournalTags.clipping("c2")).assertDoesNotExist()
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

    @Test fun `stars alone still ask when the book was read`() {
        show(state(editing = Editing("work-99", 99, needsDate = true), reviews = mapOf(99L to MyReview(8, ""))))
        // The book is filed at the bottom, under "Earlier".
        rule.onNodeWithTag(JournalTags.LIST).performScrollToNode(hasTestTag(JournalTags.EDITOR_BODY))
        rule.onNodeWithTag(JournalTags.EDITOR_BODY).performTextInput("Years ago")
        rule.onNodeWithTag(JournalTags.SAVE).performScrollTo().performClick()
        // Month and year by default, not "just keep the review".
        assertEquals(1, saved.size)
        assertTrue(saved.single().third?.year != null)
    }

    @Test fun `a page of a book that is not on the phone is loaded only when asked`() {
        val asked = mutableListOf<Boolean>()
        val page = Clipping("p1", 3, 31, ItemKind.Pdf, ClippingKind.Page, null, null, null, 0, null, null, null, 1)
        showBook(listOf(page)) { _, _, download ->
            asked += download
            if (download) ClippingPicture.Unavailable else ClippingPicture.NotHere
        }
        rule.onNodeWithText(string(R.string.clipping_image_not_here)).assertIsDisplayed()
        rule.onNodeWithTag(JournalTags.loadPicture("p1")).performClick()
        rule.onNodeWithText(string(R.string.clipping_image_missing)).assertIsDisplayed()
        assertEquals(listOf(false, true), asked)
    }

    /** A dialog with a text field never lets the clock rest: it is stepped by hand. */
    private fun openDialog(click: () -> Unit) {
        rule.waitForIdle()
        rule.mainClock.autoAdvance = false
        click()
        repeat(8) {
            org.robolectric.Shadows
                .shadowOf(android.os.Looper.getMainLooper())
                .idle()
            rule.mainClock.advanceTimeByFrame()
        }
    }

    private fun summaryDto(goal: Long?) = JournalSummaryDto(2025, 9, 7, 0, 0.0, 0, goal = goal)

    // The dialog it opens is the one of the next test; with an empty field its clock never rests here.
    @Test fun `the closed stats card offers a reading goal`() {
        var toggled = 0
        val empty = JournalData(buildJournal(emptyList(), emptyMap(), { JournalBook(it, "") }), emptyList(), books)
        rule.setContent {
            MoreaderTheme { JournalScreen(JournalState(data = empty, year = 2025), actions.copy(onToggleStats = { toggled++ })) }
        }
        rule.onNodeWithTag(JournalTags.SET_GOAL).assertIsDisplayed().assertHasClickAction()
        rule.onNodeWithTag(JournalTags.GOAL).assertDoesNotExist()
        assertEquals(0, toggled)
    }

    @Test fun `the goal counts each book once, and its line opens the dialog`() {
        // The same book finished twice, and another one.
        val twice =
            listOf(
                JournalRead(1, 1, ReadStatus.Finished, finishedOn = "2025-01-10"),
                JournalRead(2, 1, ReadStatus.Finished, finishedOn = "2025-03-10"),
                JournalRead(3, 2, ReadStatus.Finished, finishedOn = "2025-04-10"),
                JournalRead(4, 3, ReadStatus.Abandoned, finishedOn = "2025-04-10"),
            )
        val built = JournalData(buildJournal(twice, emptyMap(), { JournalBook(it, "Book $it") }), emptyList(), books)
        var toggled = 0
        rule.setContent {
            MoreaderTheme {
                JournalScreen(
                    JournalState(data = built, year = 2025, summary = summaryDto(30)),
                    actions.copy(onToggleStats = { toggled++ }),
                )
            }
        }
        rule.onNodeWithText(context.getString(R.string.stats_goal, 2, 30)).assertIsDisplayed()
        openDialog { rule.onNodeWithTag(JournalTags.GOAL_LINE).performClick() }
        rule.onNodeWithText(string(R.string.stats_goal_books)).assertIsDisplayed()
        assertEquals(0, toggled)
    }

    @Test fun `each card says its date in its own words`() {
        val reads =
            listOf(
                JournalRead(1, 1, ReadStatus.Finished, startedOn = "2026-11-01", finishedOn = "2026-11-20"),
                JournalRead(2, 2, ReadStatus.Finished, finishedOn = "2026-03-01", precision = DatePrecision.Month),
                JournalRead(3, 3, ReadStatus.Finished, precision = DatePrecision.Unknown),
                JournalRead(4, 4, ReadStatus.Abandoned, finishedOn = "2026-02-03"),
                JournalRead(5, 5, ReadStatus.Reading, startedOn = "2026-01-05"),
            )
        val built =
            buildJournal(
                reads,
                mapOf(5L to MyReview(8, "so far"), 6L to MyReview(9, "long ago")),
                { JournalBook(it, "Book $it") },
            )
        rule.setContent {
            MoreaderTheme { JournalScreen(JournalState(data = JournalData(built, emptyList(), books), year = 2026), actions) }
        }

        fun says(
            key: String,
            text: String,
        ) {
            rule.onNodeWithTag(JournalTags.LIST).performScrollToNode(hasTestTag(JournalTags.entry(key)))
            rule.onNodeWithTag(JournalTags.dates(key), useUnmergedTree = true).assertTextEquals(text)
        }
        says("read-5", context.getString(R.string.journal_dates_started, "Jan 5, 2026"))
        says("read-1", context.getString(R.string.journal_finished_started, "Nov 20, 2026", "Nov 1"))
        says("read-2", context.getString(R.string.journal_finished_in, "March 2026"))
        says("read-4", context.getString(R.string.journal_abandoned_on, "Feb 3, 2026"))
        says("read-3", string(R.string.journal_add_finish_date))
        says("work-6", string(R.string.journal_add_finish_date))
    }

    @Test fun `the sheet saves the choice`() {
        val saved = mutableListOf<FinishForm>()
        val initial = finishForm(null, LocalDate.of(2026, 12, 22))
        rule.setContent { MoreaderTheme { FinishDatesContent(initial, { saved += it }, today = LocalDate.of(2026, 12, 22)) } }
        rule.onNodeWithTag(JournalTags.mode(FinishMode.Unknown)).performClick()
        rule.onNodeWithTag(JournalTags.DATES_STARTED).assertDoesNotExist()
        rule.onNodeWithTag(JournalTags.DATES_SAVE).performScrollTo().performClick()
        assertEquals(listOf(initial.copy(mode = FinishMode.Unknown)), saved)
    }
}
