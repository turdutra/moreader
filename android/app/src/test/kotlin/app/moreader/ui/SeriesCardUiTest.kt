package app.moreader.ui

import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.paging.LoadState
import androidx.paging.LoadStates
import androidx.paging.PagingData
import androidx.paging.compose.collectAsLazyPagingItems
import app.moreader.R
import app.moreader.data.library.LibraryFilter
import app.moreader.data.model.ItemKind
import app.moreader.data.model.LibraryCard
import app.moreader.data.model.SeriesEntry
import app.moreader.support.plural
import app.moreader.support.string
import app.moreader.support.summary
import app.moreader.ui.common.LocalSeriesOnPhoneOnly
import app.moreader.ui.library.CardSelection
import app.moreader.ui.library.LibraryContent
import app.moreader.ui.library.SelectionTags
import app.moreader.ui.library.SeriesWords
import app.moreader.ui.series.SeriesTags
import app.moreader.ui.theme.MoreaderTheme
import kotlinx.coroutines.flow.flowOf
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** A series among the books (ADR 0034). */
@Config(qualifiers = "w411dp-h891dp")
@RunWith(RobolectricTestRunner::class)
class SeriesCardUiTest {
    @Suppress("DEPRECATION")
    @get:Rule
    val rule = createComposeRule()

    private val notLoading = LoadState.NotLoading(endOfPaginationReached = true)
    private val tower =
        SeriesEntry(
            9,
            "Dark Tower",
            workCount = 12,
            matchingCount = 4,
            finishedCount = 3,
            coverUrl = null,
            kinds = listOf(ItemKind.Audio, ItemKind.Epub),
        )

    private var words by mutableStateOf(SeriesWords())
    private var selection by mutableStateOf<CardSelection?>(null)
    private var here by mutableStateOf<Set<Long>?>(null)
    private val opened = mutableListOf<Long>()
    private val openedSeries = mutableListOf<Long>()

    private fun show() {
        val data =
            PagingData.from(
                listOf<LibraryCard>(tower, summary(1, "Emma")),
                sourceLoadStates = LoadStates(notLoading, notLoading, notLoading),
            )
        rule.setContent {
            val works = flowOf(data).collectAsLazyPagingItems()
            CompositionLocalProvider(LocalSeriesOnPhoneOnly provides here) {
                MoreaderTheme {
                    LibraryContent(
                        works = works,
                        continueItems = emptyList(),
                        filtering = false,
                        selectedWorkId = null,
                        onRefresh = {},
                        onOpenWork = { opened += it },
                        onContinue = {},
                        onContinueOther = { _, _ -> },
                        selection = selection,
                        entries = true,
                        onOpenSeries = { openedSeries += it },
                        series = words,
                    )
                }
            }
        }
    }

    private fun count() = plural(R.plurals.series_books, 12) + " · " + plural(R.plurals.series_books_read, 3)

    @Test fun `a series card counts its books, names their formats and opens the series`() {
        show()
        rule.onNodeWithText("Dark Tower").assertIsDisplayed()
        rule.onNodeWithText("Audiobook · EPUB").assertIsDisplayed()
        rule.onNodeWithContentDescription(string(R.string.series_card_description, count()), useUnmergedTree = true).assertExists()
        rule.onNodeWithTag(SeriesTags.card(9)).performClick()
        assertEquals(listOf(9L), openedSeries)
        assertEquals(emptyList<Long>(), opened)
    }

    @Test fun `with a search or a filter it says how many match`() {
        show()
        words = SeriesWords(searching = true)
        rule.onNodeWithText(string(R.string.series_match, 4, 12), useUnmergedTree = true).assertExists()
        words = SeriesWords(LibraryFilter(formats = setOf(ItemKind.Audio)))
        rule.onNodeWithText(string(R.string.series_match_audio, 4, 12), useUnmergedTree = true).assertExists()
        words = SeriesWords(LibraryFilter(genres = setOf("fantasy")))
        rule.onNodeWithText(string(R.string.series_match, 4, 12), useUnmergedTree = true).assertExists()
    }

    @Test fun `while selecting it shows whether all, some or none of its books are selected`() {
        val toggled = mutableListOf<Long>()
        val needed = mutableListOf<Long>()

        fun selecting(
            ids: Set<Long>,
            books: Map<Long, List<Long>>,
        ) = CardSelection(true, ids, books, { toggled += it }, { needed += it }) {}

        fun state(value: ToggleableState) =
            rule
                .onNodeWithTag(SeriesTags.card(9))
                .assert(SemanticsMatcher.expectValue(SemanticsProperties.ToggleableState, value))

        selection = selecting(setOf(2), emptyMap())
        show()
        rule.waitForIdle()
        assertEquals(listOf(9L), needed)
        selection = selecting(setOf(2), mapOf(9L to listOf(2L, 3L)))
        state(ToggleableState.Indeterminate)
        selection = selecting(setOf(2, 3), mapOf(9L to listOf(2L, 3L)))
        state(ToggleableState.On)
        rule.onNodeWithTag(SelectionTags.seriesMark(9), useUnmergedTree = true).assertExists()
        rule.onNodeWithTag(SeriesTags.card(9)).performClick()
        assertEquals(listOf(9L), toggled)
        assertEquals(emptyList<Long>(), openedSeries)
    }

    @Test fun `offline a series with nothing on the phone says so`() {
        here = emptySet()
        show()
        rule.onNodeWithText("Audiobook · EPUB · " + string(R.string.not_on_phone), useUnmergedTree = true).assertExists()
    }
}
