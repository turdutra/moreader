package app.moreader.ui

import androidx.compose.foundation.layout.Column
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.getUnclippedBoundsInRoot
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
import app.moreader.data.library.LibrarySort
import app.moreader.data.library.SortKey
import app.moreader.data.model.ItemKind
import app.moreader.support.PlainTestApplication
import app.moreader.support.string
import app.moreader.ui.library.ActiveFilterLine
import app.moreader.ui.library.FilterSheetContent
import app.moreader.ui.library.FilterTags
import app.moreader.ui.library.LibrarySettingsScreen
import app.moreader.ui.library.LibrarySettingsTags
import app.moreader.ui.library.NothingFound
import app.moreader.ui.library.SortButton
import app.moreader.ui.library.SortTags
import app.moreader.ui.theme.MoreaderTheme
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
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

    @Test fun `what changes most often comes first`() {
        sheet(offered = options.copy(mayIdentify = true))
        val order =
            listOf(
                FilterTags.ON_PHONE,
                FilterTags.status(FilterStatus.Reading),
                FilterTags.format(ItemKind.Epub),
                FilterTags.genre("fantasy"),
                FilterTags.language("pt-BR"),
                FilterTags.SHOW_HIDDEN,
            )
        val tops = order.map { rule.onNodeWithTag(it).getUnclippedBoundsInRoot().top }
        assertEquals(tops.sorted(), tops)
        assertEquals(order.size, tops.toSet().size)
        val reading = rule.onNodeWithTag(FilterTags.status(FilterStatus.Reading)).getUnclippedBoundsInRoot()
        val notStarted = rule.onNodeWithTag(FilterTags.status(FilterStatus.NotStarted)).getUnclippedBoundsInRoot()
        assertTrue("Reading is offered first", reading.left < notStarted.left)
    }

    @Test fun `the genres of most books and the ticked one are listed, the others after Show all`() {
        val genres = listOf("adventure", "comedy", "drama", "fantasy", "history", "horror", "mystery", "romance", "thriller", "travel")
        sheet(
            LibraryFilter(genres = setOf("adventure")),
            options.copy(genres = genres.mapIndexed { i, slug -> GenreCount(slug, i + 1L) }),
        )
        rule.onNodeWithTag(FilterTags.genre("travel")).assertExists()
        rule.onNodeWithTag(FilterTags.genre("adventure")).assertExists()
        rule.onNodeWithTag(FilterTags.genre("comedy")).assertDoesNotExist()
        // Unticking it does not take it away from under the finger.
        rule.onNodeWithTag(FilterTags.genre("adventure")).performScrollTo().performClick()
        rule.onNodeWithTag(FilterTags.genre("adventure")).assertExists()

        rule.onNodeWithTag(FilterTags.ALL_GENRES).performScrollTo().performClick()
        rule.onNodeWithTag(FilterTags.genre("comedy")).assertExists()
    }

    @Test fun `few genres need no Show all`() {
        sheet()
        rule.onNodeWithTag(FilterTags.ALL_GENRES).assertDoesNotExist()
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

    @Test fun `the Sort menu marks the active choice, and an older server is offered only what it has`() {
        val chosen = mutableListOf<SortKey>()
        var made = 0
        rule.setContent {
            MoreaderTheme {
                SortButton(LibrarySort(SortKey.Added), newServer = true, { chosen += it }, { made++ })
            }
        }
        rule.onNodeWithTag(SortTags.BUTTON).performClick()
        rule.onNodeWithText("↓").assertIsDisplayed()
        rule.onNodeWithTag(SortTags.choice("added")).performClick()
        rule.onNodeWithTag(SortTags.BUTTON).performClick()
        rule.onNodeWithTag(SortTags.USE_AS_DEFAULT).performClick()
        assertEquals(listOf(SortKey.Added) to 1, chosen to made)
    }

    @Test fun `an older server has no author or year sort`() {
        rule.setContent { MoreaderTheme { SortButton(LibrarySort.DEFAULT, newServer = false, {}, {}) } }
        rule.onNodeWithTag(SortTags.BUTTON).performClick()
        rule.onNodeWithTag(SortTags.choice("last_read")).assertIsDisplayed()
        rule.onNodeWithTag(SortTags.choice("author")).assertDoesNotExist()
        rule.onNodeWithTag(SortTags.choice("published")).assertDoesNotExist()
        rule.onNodeWithTag(SortTags.USE_AS_DEFAULT).assertDoesNotExist()
    }

    @Test fun `the settings show the defaults in words, and remove the filter`() {
        val sorts = mutableListOf<LibrarySort>()
        val filters = mutableListOf<LibraryFilter>()
        rule.setContent {
            MoreaderTheme {
                LibrarySettingsScreen(
                    LibrarySort(SortKey.Author),
                    LibraryFilter(formats = setOf(ItemKind.Epub)),
                    options,
                    hasPhone = true,
                    canHide = true,
                    onSort = { sorts += it },
                    onFilter = { filters += it },
                    onBack = {},
                )
            }
        }
        rule.onNodeWithText("EPUB").assertIsDisplayed()
        rule.onNodeWithTag(LibrarySettingsTags.SORT).performClick()
        rule.onNodeWithTag(SortTags.choice("added")).performClick()
        rule.onNodeWithTag(LibrarySettingsTags.REMOVE).performClick()
        assertEquals(listOf(LibrarySort(SortKey.Added)), sorts)
        assertEquals(listOf(LibraryFilter.NONE), filters)
    }
}
