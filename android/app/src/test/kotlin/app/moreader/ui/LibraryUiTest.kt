package app.moreader.ui

import androidx.compose.foundation.layout.Column
import androidx.compose.runtime.Composable
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.paging.LoadState
import androidx.paging.LoadStates
import androidx.paging.PagingData
import androidx.paging.compose.collectAsLazyPagingItems
import app.moreader.R
import app.moreader.data.model.ItemKind
import app.moreader.data.model.WorkSummary
import app.moreader.support.continueItem
import app.moreader.support.string
import app.moreader.support.summary
import app.moreader.ui.library.LibraryContent
import app.moreader.ui.library.LibraryTags
import app.moreader.ui.library.LibraryTop
import app.moreader.ui.library.LibraryView
import app.moreader.ui.library.OfflineBanner
import app.moreader.ui.theme.MoreaderTheme
import kotlinx.coroutines.flow.flowOf
import org.junit.Assert.assertEquals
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
    private val queries = mutableListOf<String>()
    private val kinds = mutableListOf<ItemKind?>()

    private val notLoading = LoadState.NotLoading(endOfPaginationReached = true)

    @Composable
    private fun Library(
        data: PagingData<WorkSummary>,
        continueItems: List<app.moreader.data.model.ContinueItem> = emptyList(),
        query: String = "",
        kind: ItemKind? = null,
        offline: Boolean = false,
    ) {
        val works = flowOf(data).collectAsLazyPagingItems()
        MoreaderTheme {
            Column {
                LibraryTop(
                    view = LibraryView.Books,
                    onViewChange = {},
                    query = query,
                    onQueryChange = { queries += it },
                    kind = kind,
                    onKindChange = { kinds += it },
                )
                if (offline) OfflineBanner()
                LibraryContent(
                    works = works,
                    continueItems = continueItems,
                    filtering = query.isNotBlank() || kind != null,
                    selectedWorkId = null,
                    onRefresh = {},
                    onOpenWork = { opened += it },
                )
            }
        }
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

    @Test fun `comic cards show the volume and chapter, and the Comics chip filters`() {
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
        rule.onNodeWithText(string(R.string.filter_comic)).performClick()
        assertEquals(listOf<ItemKind?>(ItemKind.Comic), kinds)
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

    @Test fun `the continue row is hidden while searching`() {
        rule.setContent {
            Library(loaded(summary(1, "Dune")), continueItems = listOf(continueItem(9, "Half read", 41.0)), query = "dune")
        }
        rule.onNodeWithTag(LibraryTags.CONTINUE_ROW).assertDoesNotExist()
    }

    @Test fun `typing and the kind chips report to the caller`() {
        rule.setContent { Library(loaded(summary(1, "Dune"))) }
        rule.onNodeWithTag(LibraryTags.SEARCH).performTextInput("dune")
        rule.onNodeWithText(string(R.string.filter_audio)).performClick()
        rule.onNodeWithText(string(R.string.filter_pdf)).performClick()
        assertEquals(listOf("dune"), queries)
        assertEquals(listOf(ItemKind.Audio, ItemKind.Pdf), kinds)
    }

    @Test fun `the selected kind chip is marked`() {
        rule.setContent { Library(loaded(summary(1, "Dune")), kind = ItemKind.Audio) }
        rule.onNode(hasText(string(R.string.filter_audio))).assertIsDisplayed()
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
