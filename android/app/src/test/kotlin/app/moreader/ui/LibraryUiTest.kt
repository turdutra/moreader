package app.moreader.ui

import androidx.compose.foundation.layout.Column
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.SemanticsNodeInteraction
import androidx.compose.ui.test.assertContentDescriptionEquals
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertTextContains
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.getBoundsInRoot
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.unit.dp
import androidx.paging.LoadState
import androidx.paging.LoadStates
import androidx.paging.PagingData
import androidx.paging.compose.collectAsLazyPagingItems
import app.moreader.R
import app.moreader.data.library.LibrarySort
import app.moreader.data.library.SortKey
import app.moreader.data.model.ContinueOther
import app.moreader.data.model.ItemKind
import app.moreader.data.model.WorkSummary
import app.moreader.support.continueItem
import app.moreader.support.string
import app.moreader.support.summary
import app.moreader.ui.library.CardSelection
import app.moreader.ui.library.LibraryContent
import app.moreader.ui.library.LibraryHeading
import app.moreader.ui.library.LibraryTags
import app.moreader.ui.library.LibraryTop
import app.moreader.ui.library.LibraryView
import app.moreader.ui.library.OfflineBanner
import app.moreader.ui.library.SortButton
import app.moreader.ui.library.SortTags
import app.moreader.ui.theme.MoreaderTheme
import kotlinx.coroutines.flow.flowOf
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

// A tall phone: the default Robolectric screen is too small to show a whole form.
@Config(qualifiers = "w411dp-h891dp")
@RunWith(RobolectricTestRunner::class)
class LibraryUiTest {
    // The v2 rule queues coroutine work instead of running it at once; these tests rely on the v1 behaviour.
    @Suppress("DEPRECATION")
    @get:Rule
    val rule = createComposeRule()

    private val opened = mutableListOf<Long>()
    private val continued = mutableListOf<Long>()
    private val queries = mutableListOf<String>()
    private var filters = 0
    private var sort by mutableStateOf(LibrarySort.DEFAULT)
    private val sorts = mutableListOf<SortKey>()

    private val notLoading = LoadState.NotLoading(endOfPaginationReached = true)

    @Composable
    private fun Library(
        data: PagingData<WorkSummary>,
        continueItems: List<app.moreader.data.model.ContinueItem> = emptyList(),
        query: String = "",
        kind: ItemKind? = null,
        offline: Boolean = false,
        selection: CardSelection? = null,
        /** The views of the switch; none: the server has shelves, so there is no switch (ADR 0036). */
        views: List<LibraryView> = LibraryView.entries,
    ) {
        val works = flowOf(data).collectAsLazyPagingItems()
        MoreaderTheme {
            Column {
                LibraryTop(
                    view = LibraryView.Books,
                    onViewChange = {},
                    query = query,
                    onQueryChange = { queries += it },
                    filterCount = if (kind == null) 0 else 1,
                    onFilter = { filters++ },
                    views = views,
                    sortButton = { if (views.isNotEmpty()) SortChoice() },
                )
                if (offline) OfflineBanner()
                LibraryContent(
                    works = works,
                    continueItems = continueItems,
                    filtering = query.isNotBlank() || kind != null,
                    selectedWorkId = null,
                    onRefresh = {},
                    onOpenWork = { opened += it },
                    onContinue = { continued += it.itemId },
                    onContinueOther = { _, other -> continued += other.itemId },
                    selection = selection,
                    heading =
                        if (views.isEmpty()) {
                            { LibraryHeading(filtering = query.isNotBlank() || kind != null) { SortChoice(words = true) } }
                        } else {
                            null
                        },
                )
            }
        }
    }

    @Composable
    private fun SortChoice(words: Boolean = false) =
        SortButton(sort, newServer = true, onChoose = { sorts += it }, onUseAsDefault = {}, words = words)

    /** A finger gets 48 dp, also where the button is drawn smaller. */
    private fun assertTouchTarget(node: SemanticsNodeInteraction) {
        val touch = node.fetchSemanticsNode().touchBoundsInRoot
        val least = with(rule.density) { 48.dp.toPx() } - 1
        assertTrue("touch target $touch", touch.width >= least && touch.height >= least)
    }

    private fun loaded(vararg works: WorkSummary) =
        PagingData.from(
            works.toList(),
            sourceLoadStates = LoadStates(notLoading, notLoading, notLoading),
        )

    @Test fun `the grid shows covers' titles and authors, and a tap opens the work`() {
        rule.setContent {
            Library(loaded(summary(1, "Dune", "Frank Herbert"), summary(2, "Emma", "Jane Austen", listOf(ItemKind.Epub, ItemKind.Audio))))
        }
        rule.onNodeWithText("Dune").assertIsDisplayed()
        rule.onNodeWithText("Frank Herbert").assertIsDisplayed()
        rule.onNodeWithText("EPUB · Audiobook").assertIsDisplayed()
        rule.onNodeWithTag("work-2").performClick()
        assertEquals(listOf(2L), opened)
    }

    @Test fun `comic cards show the volume and chapter`() {
        rule.setContent {
            Library(
                loaded(
                    summary(1, "Akira", kinds = listOf(ItemKind.Comic)).copy(volumeNumber = 2.0, chapterNumber = 10.0),
                    summary(2, "Berserk", kinds = listOf(ItemKind.Comic)).copy(volumeNumber = 3.0),
                    summary(3, "Chapter only", kinds = listOf(ItemKind.Comic)).copy(chapterNumber = 44.5),
                    summary(4, "Novel"),
                ),
            )
        }
        rule.onNodeWithText("Vol. 2 Ch. 10").assertIsDisplayed()
        rule.onNodeWithText("Vol. 3").assertIsDisplayed()
        rule.onNodeWithText("Ch. 44.5").assertIsDisplayed()
        rule.onNodeWithTag("work-4-volume").assertDoesNotExist()
    }

    @Test fun `the continue row shows unfiltered, with progress`() {
        rule.setContent {
            Library(loaded(summary(1, "Dune")), continueItems = listOf(continueItem(9, "Half read", 41.0)))
        }
        rule.onNodeWithTag(LibraryTags.CONTINUE_ROW).assertIsDisplayed()
        rule.onNodeWithText(string(R.string.continue_title)).assertIsDisplayed()
        rule.onNodeWithText("Half read").assertIsDisplayed()
        rule.onNodeWithText("EPUB · 41%").assertIsDisplayed()
    }

    @Test fun `a tap in the continue row goes on reading, not to the book's page`() {
        rule.setContent {
            Library(loaded(summary(1, "Dune")), continueItems = listOf(continueItem(9, "Half read", 41.0)))
        }
        rule.onNodeWithTag(LibraryTags.continueItem(90)).performClick()
        assertEquals(listOf(90L), continued)
        assertEquals(emptyList<Long>(), opened)
    }

    @Test fun `the other format of a book in the continue row is one tap too`() {
        val both = continueItem(9, "Half read", 41.0).copy(other = ContinueOther(91, ItemKind.Audio))
        rule.setContent { Library(loaded(summary(1, "Dune")), continueItems = listOf(both)) }
        val listen = rule.onNodeWithTag(LibraryTags.continueOther(91))
        listen.assertContentDescriptionEquals(string(R.string.continue_listen_to, "Half read"))
        assertTouchTarget(listen)
        listen.performClick()
        rule.onNodeWithTag(LibraryTags.continueItem(90)).performClick()
        assertEquals(listOf(91L, 90L), continued)
    }

    @Test fun `the next volume in the continue row says so instead of how far it is`() {
        rule.setContent {
            Library(loaded(summary(1, "Dune")), continueItems = listOf(continueItem(9, "Vol. 5", 0.0).copy(next = true)))
        }
        rule.onNodeWithText(string(R.string.continue_next)).assertIsDisplayed()
        rule.onNodeWithText("0%", substring = true).assertDoesNotExist()
    }

    @Test fun `while selecting, a tap in the continue row selects the book`() {
        val toggled = mutableListOf<Long>()
        rule.setContent {
            Library(
                loaded(summary(1, "Dune")),
                continueItems = listOf(continueItem(9, "Half read", 41.0)),
                selection = CardSelection(true, emptySet()) { toggled += it },
            )
        }
        rule.onNodeWithTag(LibraryTags.continueItem(90)).performClick()
        assertEquals(listOf(9L), toggled)
        assertEquals(emptyList<Long>(), continued)
    }

    @Test fun `the continue row is hidden while searching`() {
        rule.setContent {
            Library(loaded(summary(1, "Dune")), continueItems = listOf(continueItem(9, "Half read", 41.0)), query = "dune")
        }
        rule.onNodeWithTag(LibraryTags.CONTINUE_ROW).assertDoesNotExist()
    }

    @Test fun `typing and the Filter button report to the caller`() {
        rule.setContent { Library(loaded(summary(1, "Dune"))) }
        rule.onNodeWithTag(LibraryTags.SEARCH).performTextInput("dune")
        rule.onNodeWithTag(LibraryTags.FILTER).performClick()
        assertEquals(listOf("dune"), queries)
        assertEquals(1, filters)
    }

    @Test fun `the Filter button says how many filters are on`() {
        rule.setContent { Library(loaded(summary(1, "Dune")), kind = ItemKind.Audio) }
        rule.onNodeWithText("1", useUnmergedTree = true).assertIsDisplayed()
    }

    @Test fun `with shelves the Filter button is inside the search field and no row is under it`() {
        rule.setContent { Library(loaded(summary(1, "Dune")), views = emptyList()) }
        LibraryView.entries.forEach { rule.onNodeWithTag(LibraryTags.view(it)).assertDoesNotExist() }
        val field = rule.onNodeWithTag(LibraryTags.SEARCH).getBoundsInRoot()
        val filter = rule.onNodeWithTag(LibraryTags.FILTER)
        assertTouchTarget(filter)
        val at = filter.getBoundsInRoot()
        assertTrue("inside the field", at.left > field.left && at.right <= field.right)
        assertTrue("on its line", at.top >= field.top && at.bottom <= field.bottom)
        filter.performClick()
        assertEquals(1, filters)
        // The list starts right under the field.
        assertTrue(rule.onNodeWithTag(LibraryTags.GRID).getBoundsInRoot().top - field.bottom < 16.dp)
    }

    @Test fun `with text the clear button comes before Filter, which keeps its badge`() {
        rule.setContent { Library(loaded(summary(1, "Dune")), query = "du", kind = ItemKind.Audio, views = emptyList()) }
        val clear = rule.onNodeWithContentDescription(string(R.string.library_search_clear))
        val filter = rule.onNodeWithTag(LibraryTags.FILTER).getBoundsInRoot()
        assertTrue(clear.getBoundsInRoot().right <= filter.left)
        rule.onNodeWithText("1", useUnmergedTree = true).assertIsDisplayed()
        clear.performClick()
        assertEquals(listOf(""), queries)
    }

    @Test fun `the line with the sort is below Continue and above the books, and opens the menu`() {
        rule.setContent {
            Library(loaded(summary(1, "Dune")), continueItems = listOf(continueItem(9, "Half read", 41.0)), views = emptyList())
        }
        val line = rule.onNodeWithTag(LibraryTags.LIST_HEADING).getBoundsInRoot()
        assertTrue(rule.onNodeWithTag(LibraryTags.CONTINUE_ROW).getBoundsInRoot().bottom <= line.top)
        assertTrue(line.bottom <= rule.onNodeWithTag("work-1").getBoundsInRoot().top)
        rule.onNodeWithText(string(R.string.library_all_books)).assertIsDisplayed()
        rule.onNodeWithTag(SortTags.BUTTON).assertTextContains(string(R.string.sort_title))
        assertTouchTarget(rule.onNodeWithTag(SortTags.BUTTON))
        rule.onNodeWithTag(SortTags.BUTTON).performClick()
        rule.onNodeWithTag(SortTags.choice("added")).performClick()
        assertEquals(listOf(SortKey.Added), sorts)
    }

    @Test fun `the sort button says the order, with an arrow only when it is turned around`() {
        rule.setContent { Library(loaded(summary(1, "Dune")), views = emptyList()) }
        sort = LibrarySort(SortKey.Added)
        rule.onNodeWithTag(SortTags.BUTTON).assertTextEquals(string(R.string.sort_added))
        sort = LibrarySort(SortKey.Title, reversed = true)
        rule.onNodeWithTag(SortTags.BUTTON).assertTextEquals(string(R.string.sort_title) + " ↓")
    }

    @Test fun `while searching or filtering the line says Results`() {
        rule.setContent { Library(loaded(summary(1, "Dune")), kind = ItemKind.Audio, views = emptyList()) }
        rule.onNodeWithText(string(R.string.library_results)).assertIsDisplayed()
        rule.onNodeWithText(string(R.string.library_all_books)).assertDoesNotExist()
    }

    @Test fun `the line is not there when nothing was found`() {
        rule.setContent { Library(loaded(), query = "zzz", views = emptyList()) }
        rule.onNodeWithTag(LibraryTags.LIST_HEADING).assertDoesNotExist()
    }

    @Test fun `the line is not there while the first books load`() {
        rule.setContent {
            Library(
                PagingData.empty(sourceLoadStates = LoadStates(LoadState.Loading, notLoading, notLoading)),
                views = emptyList(),
            )
        }
        rule.onNodeWithTag(LibraryTags.LIST_HEADING).assertDoesNotExist()
    }

    @Test fun `a Continue row that arrives after the books is on screen, above the line`() {
        var continuing by mutableStateOf(emptyList<app.moreader.data.model.ContinueItem>())
        rule.setContent {
            Library(loaded(summary(1, "Dune")), continueItems = continuing, views = emptyList())
        }
        rule.onNodeWithTag(LibraryTags.LIST_HEADING).assertIsDisplayed()
        continuing = listOf(continueItem(9, "Half read", 41.0))
        rule.onNodeWithTag(LibraryTags.CONTINUE_ROW).assertIsDisplayed()
    }

    @Test fun `an older server keeps the row with the switch, Sort and Filter`() {
        rule.setContent {
            Library(loaded(summary(1, "Dune")), views = listOf(LibraryView.Books, LibraryView.Folders))
        }
        val field = rule.onNodeWithTag(LibraryTags.SEARCH).getBoundsInRoot()
        val row = rule.onNodeWithTag(LibraryTags.view(LibraryView.Books)).getBoundsInRoot()
        assertTrue(row.top >= field.bottom)
        for (tag in listOf(LibraryTags.FILTER, SortTags.BUTTON)) {
            assertTrue(tag, rule.onNodeWithTag(tag).getBoundsInRoot().top >= field.bottom)
        }
        rule.onNodeWithTag(LibraryTags.LIST_HEADING).assertDoesNotExist()
    }

    @Test fun `an empty library explains how books get there`() {
        rule.setContent { Library(loaded()) }
        rule.onNodeWithText(string(R.string.library_empty_title)).assertIsDisplayed()
        rule.onNodeWithText(string(R.string.library_empty_body)).assertIsDisplayed()
    }

    @Test fun `an empty search result says nothing matched`() {
        rule.setContent { Library(loaded(), query = "zzz") }
        rule.onNodeWithText(string(R.string.library_empty_search_title)).assertIsDisplayed()
    }

    @Test fun `a failed load shows the error with a retry`() {
        val failed = LoadState.Error(java.io.IOException("down"))
        rule.setContent {
            Library(
                PagingData.empty(sourceLoadStates = LoadStates(failed, notLoading, notLoading)),
            )
        }
        rule.onNodeWithText(string(R.string.library_error_title)).assertIsDisplayed()
        rule.onNodeWithText(string(R.string.error_offline)).assertIsDisplayed()
        rule.onNodeWithText(string(R.string.retry)).assertIsDisplayed()
    }

    @Test fun `the first load shows progress, not the empty state`() {
        rule.setContent {
            Library(PagingData.empty(sourceLoadStates = LoadStates(LoadState.Loading, notLoading, notLoading)))
        }
        rule.onNodeWithText(string(R.string.library_empty_title)).assertDoesNotExist()
    }

    @Test fun `offline mode is announced`() {
        rule.setContent { Library(loaded(summary(1, "Dune")), offline = true) }
        rule.onNodeWithText(string(R.string.library_offline)).assertIsDisplayed()
    }
}
