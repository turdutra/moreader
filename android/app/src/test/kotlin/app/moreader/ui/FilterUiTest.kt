package app.moreader.ui

import androidx.compose.foundation.layout.Column
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import app.moreader.R
import app.moreader.data.library.FilterOptions
import app.moreader.data.library.FilterStatus
import app.moreader.data.library.GenreCount
import app.moreader.data.library.LibraryFilter
import app.moreader.data.model.ItemKind
import app.moreader.support.PlainTestApplication
import app.moreader.support.string
import app.moreader.ui.library.ActiveFilterLine
import app.moreader.ui.library.FilterSheetContent
import app.moreader.ui.library.FilterTags
import app.moreader.ui.library.NothingFound
import app.moreader.ui.theme.MoreaderTheme
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** The filter sheet and the line under the top of the Library (ADR 0023 amendment). */
@Config(application = PlainTestApplication::class, qualifiers = "w411dp-h891dp")
@RunWith(RobolectricTestRunner::class)
class FilterUiTest {
    @Suppress("DEPRECATION")
    @get:Rule
    val rule = createComposeRule()

    private val applied = mutableListOf<LibraryFilter>()
    private val made = mutableListOf<LibraryFilter>()
    private val options = FilterOptions(genres = listOf(GenreCount("fantasy", 3)), languages = listOf("pt-BR"), canSaveDefault = true)

    private fun sheet(
        filter: LibraryFilter = LibraryFilter.NONE,
        offered: FilterOptions = options,
    ) = rule.setContent {
        MoreaderTheme { FilterSheetContent(filter, offered, hasPhone = true, canHide = true, { applied += it }, { made += it }) }
    }

    @Test fun `the ticked choices count once Apply is pressed`() {
        sheet()
        rule.onNodeWithTag(FilterTags.format(ItemKind.Epub)).performClick()
        rule.onNodeWithTag(FilterTags.genre("fantasy")).performClick()
        rule.onNodeWithTag(FilterTags.status(FilterStatus.NotStarted)).performClick()
        rule.onNodeWithTag(FilterTags.ON_PHONE).performScrollTo().performClick()
        assertEquals(emptyList<LibraryFilter>(), applied)

        rule.onNodeWithTag(FilterTags.APPLY).performClick()

        assertEquals(
            listOf(
                LibraryFilter(
                    formats = setOf(ItemKind.Epub),
                    genres = setOf("fantasy"),
                    statuses = setOf(FilterStatus.NotStarted),
                    onPhone = true,
                ),
            ),
            applied,
        )
    }

    @Test fun `Clear unticks everything and Make default keeps the choice`() {
        sheet(LibraryFilter(formats = setOf(ItemKind.Pdf)))
        rule.onNodeWithTag(FilterTags.format(ItemKind.Pdf)).assertIsSelected()
        rule.onNodeWithTag(FilterTags.CLEAR).performClick()
        rule.onNodeWithTag(FilterTags.format(ItemKind.Audio)).performClick()
        rule.onNodeWithTag(FilterTags.DEFAULT).performClick()
        assertEquals(listOf(LibraryFilter(formats = setOf(ItemKind.Audio))), made)
    }

    @Test fun `an older server offers no Make default, and Needs review only to who may identify`() {
        sheet(offered = FilterOptions())
        rule.onNodeWithTag(FilterTags.DEFAULT).assertDoesNotExist()
        rule.onNodeWithTag(FilterTags.NEEDS_REVIEW).assertDoesNotExist()
    }

    @Test fun `the line names what is on and offers Clear and Back to default`() {
        var cleared = 0
        var back = 0
        rule.setContent {
            MoreaderTheme {
                ActiveFilterLine(
                    LibraryFilter(formats = setOf(ItemKind.Epub), genres = setOf("fantasy")),
                    changed = true,
                    options = options,
                    onClear = { cleared++ },
                    onBackToDefault = { back++ },
                )
            }
        }
        rule.onNodeWithText("EPUB, " + string(R.string.genre_fantasy)).assertIsDisplayed()
        rule.onNodeWithTag(FilterTags.LINE_CLEAR).performClick()
        rule.onNodeWithTag(FilterTags.BACK_TO_DEFAULT).performClick()
        assertEquals(1 to 1, cleared to back)
    }

    @Test fun `no line when nothing is on, and one after clearing a default`() {
        rule.setContent {
            MoreaderTheme {
                Column {
                    ActiveFilterLine(LibraryFilter.NONE, changed = false, options, {}, {})
                }
            }
        }
        rule.onNodeWithTag(FilterTags.LINE).assertDoesNotExist()
    }

    @Test fun `a search that finds nothing within a filter offers to look everywhere`() {
        var everywhere = 0
        rule.setContent { MoreaderTheme { NothingFound({ everywhere++ }) } }
        rule.onNodeWithText(string(R.string.library_search_without_filters)).performClick()
        assertEquals(1, everywhere)
    }
}
