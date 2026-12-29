package app.moreader.ui

import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.assertTextContains
import androidx.compose.ui.test.getUnclippedBoundsInRoot
import androidx.compose.ui.test.junit4.StateRestorationTester
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import app.moreader.R
import app.moreader.data.library.FilterOptions
import app.moreader.data.library.GenreCount
import app.moreader.data.library.LibraryFilter
import app.moreader.data.library.SavedFilter
import app.moreader.data.library.ShelfChoice
import app.moreader.data.library.TagChoice
import app.moreader.data.model.ItemKind
import app.moreader.data.sync.MyLibrary
import app.moreader.support.PlainTestApplication
import app.moreader.support.string
import app.moreader.ui.detail.AboutSave
import app.moreader.ui.detail.AboutSheetContent
import app.moreader.ui.detail.BookGroupTags
import app.moreader.ui.detail.GearEntry
import app.moreader.ui.detail.gearSections
import app.moreader.ui.library.FilterTags
import app.moreader.ui.library.ShelfFilterContent
import app.moreader.ui.library.ShelfFilterTags
import app.moreader.ui.library.ShelfSheetActions
import app.moreader.ui.shelves.ShelfPickerContent
import app.moreader.ui.shelves.ShelfTags
import app.moreader.ui.theme.MoreaderTheme
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** The one list of filters, the shelf picker and the genres and tags of a book (ADR 0036). */
@Config(application = PlainTestApplication::class, qualifiers = "w411dp-h2000dp")
@RunWith(RobolectricTestRunner::class)
class ShelvesUiTest {
    @Suppress("DEPRECATION")
    @get:Rule
    val rule = createComposeRule()

    private val applied = mutableListOf<LibraryFilter>()
    private val deleted = mutableListOf<Long>()

    private val options =
        FilterOptions(
            genres = listOf(GenreCount("fantasy", 31), GenreCount("classics", 12), GenreCount("romance", 9), GenreCount("war", 2)),
            languages = listOf("en"),
            libraries = listOf(MyLibrary(1, "Books", 3, false), MyLibrary(2, "Comics", 3, false)),
            shelved = true,
            shelves =
                listOf(
                    ShelfChoice(1, "Read next", 5, false),
                    ShelfChoice(2, "For the trip", 4, false),
                    ShelfChoice(3, "Favourites", 3, false),
                    ShelfChoice(4, "Someday", 1, false),
                    ShelfChoice(5, "Lent", 0, false),
                ),
            saved = listOf(SavedFilter(9, "Unread sea", "{}")),
            tags = listOf(TagChoice("sea", 4)),
        )

    private val content: @androidx.compose.runtime.Composable () -> Unit = {
        MoreaderTheme {
            ShelfFilterContent(
                LibraryFilter(shelves = setOf(5)),
                options,
                hasPhone = true,
                canHide = true,
                onApply = { applied += it },
                onMakeDefault = {},
                actions = ShelfSheetActions(onDeleteShelf = { deleted += it }),
                foundTags = null,
                offline = false,
            )
        }
    }

    @Test fun `the groups come in one order, long ones folded, what is ticked in view`() {
        rule.setContent(content)

        val order =
            listOf(
                ShelfFilterTags.saved(9),
                ShelfFilterTags.shelf(1),
                FilterTags.ON_PHONE,
                FilterTags.status(app.moreader.data.library.FilterStatus.Reading),
                ShelfFilterTags.EBOOK,
                FilterTags.genre("fantasy"),
                ShelfFilterTags.TAGS_CHOOSE,
                ShelfFilterTags.LANGUAGE_CHOOSE,
                ShelfFilterTags.LOCATION_CHOOSE,
                FilterTags.SHOW_HIDDEN,
            )
        val tops = order.map { rule.onNodeWithTag(it).getUnclippedBoundsInRoot().top }
        assertEquals(tops.sorted(), tops)
        rule.onNodeWithText(string(R.string.filter_location)).assertExists()
        // Three shelves and the ticked one; one more behind "1 more".
        rule.onNodeWithTag(ShelfFilterTags.shelf(5)).assertIsSelected()
        rule.onNodeWithTag(ShelfFilterTags.shelf(4)).assertDoesNotExist()
        rule.onNodeWithTag(FilterTags.genre("war")).assertDoesNotExist()
        rule.onNodeWithTag(ShelfFilterTags.tag("sea")).assertDoesNotExist()
        rule.onNodeWithTag(FilterTags.format(ItemKind.Pdf)).assertDoesNotExist()

        rule.onNodeWithTag(ShelfFilterTags.SHELVES_MORE).performClick()
        rule.onNodeWithTag(ShelfFilterTags.shelf(4)).assertExists()
        rule.onNodeWithTag(ShelfFilterTags.GENRE_MORE).performClick()
        rule.onNodeWithTag(FilterTags.genre("war")).assertExists()

        rule.onNodeWithTag(ShelfFilterTags.EBOOK).performClick()
        rule.onNodeWithTag(ShelfFilterTags.TAGS_CHOOSE).performClick()
        rule.onNodeWithTag(ShelfFilterTags.tag("sea")).performClick()
        rule.onNodeWithTag(FilterTags.APPLY).performClick()

        assertEquals(
            LibraryFilter(
                shelves = setOf(5),
                formats = setOf(ItemKind.Epub, ItemKind.Pdf, ItemKind.Mobi, ItemKind.Fb2),
                tags = setOf("sea"),
            ),
            applied.single(),
        )
    }

    @Test fun `a shelf the server does not know yet is not kept in a default or a saved filter`() {
        var filter by mutableStateOf(LibraryFilter(shelves = setOf(1, -1)))
        rule.setContent {
            MoreaderTheme {
                key(filter) {
                    ShelfFilterContent(
                        filter,
                        options.copy(canSaveDefault = true),
                        hasPhone = true,
                        canHide = true,
                        onApply = {},
                        onMakeDefault = {},
                        actions = ShelfSheetActions(),
                        foundTags = null,
                        offline = false,
                    )
                }
            }
        }
        // Both would be kept without it, and show more than what is ticked.
        rule.onNodeWithTag(ShelfFilterTags.MENU).assertDoesNotExist()

        filter = LibraryFilter(shelves = setOf(1, 12))
        rule.onNodeWithTag(ShelfFilterTags.MENU).performClick()
        rule.onNodeWithTag(FilterTags.DEFAULT).assertExists()
        rule.onNodeWithTag(ShelfFilterTags.SAVE).assertExists()
    }

    // No dialog with a text field here: one never lets the test harness come to rest after a restore.
    @Test fun `ticks, open groups and a question come back after the process was killed`() {
        val restoration = StateRestorationTester(rule)
        restoration.setContent(content)
        rule.onNodeWithTag(ShelfFilterTags.shelf(2)).performClick()
        rule.onNodeWithTag(ShelfFilterTags.TAGS_CHOOSE).performClick()
        rule.onNodeWithTag(ShelfFilterTags.TAG_FIND).performTextInput("se")
        rule.onNodeWithTag(ShelfFilterTags.SHELVES_EDIT).performClick()
        rule.onNodeWithTag(ShelfFilterTags.delete(3)).performClick()

        restoration.emulateSavedInstanceStateRestore()

        rule.onNodeWithTag(ShelfFilterTags.DIALOG_OK).performClick()
        assertEquals(listOf(3L), deleted)
        rule.onNodeWithTag(ShelfFilterTags.shelf(2)).assertIsSelected()
        rule.onNodeWithTag(ShelfFilterTags.TAG_FIND).assertTextContains("se")
    }

    @Test fun `the picker ticks a shelf and makes a new one`() {
        val picked = mutableListOf<Pair<Long, Boolean>>()
        val made = mutableListOf<String>()
        rule.setContent {
            MoreaderTheme {
                ShelfPickerContent("Shelves", options.shelves, setOf(1), { s, add -> picked += s.id to add }, { made += it })
            }
        }
        rule.onNodeWithTag(ShelfTags.choice(1)).performClick()
        rule.onNodeWithTag(ShelfTags.choice(2)).performClick()
        rule.onNodeWithTag(ShelfTags.NEW_NAME).performTextInput("Winter")
        rule.onNodeWithTag(ShelfTags.NEW_CREATE).performClick()

        assertEquals(listOf(1L to false, 2L to true), picked)
        assertEquals(listOf("Winter"), made)
    }

    private val sent = mutableListOf<Triple<List<String>?, List<String>?, Boolean>>()

    private fun editor(offline: Boolean = false) =
        rule.setContent {
            MoreaderTheme {
                AboutSheetContent(
                    listOf("war"),
                    listOf("sea"),
                    AboutSave(),
                    offline,
                    { g, t, found -> sent += Triple(g, t, found) },
                    {},
                )
            }
        }

    @Test fun `saving sends only what was changed`() {
        editor()
        rule.onNodeWithTag(BookGroupTags.TAG_NAME).performScrollTo().performTextInput("ships")
        rule.onNodeWithTag(BookGroupTags.TAG_ADD).performClick()
        rule.onNodeWithTag(BookGroupTags.SAVE).performClick()
        rule.onNodeWithTag(BookGroupTags.AS_FOUND).performClick()

        assertEquals(listOf(Triple(null, listOf("sea", "ships"), false), Triple(null, null, true)), sent)
        rule.onNodeWithText(string(R.string.about_for_everyone)).assertIsDisplayed()
    }

    @Test fun `without the server nothing can be saved`() {
        editor(offline = true)
        rule.onNodeWithTag(BookGroupTags.SAVE).assertIsNotEnabled()
        rule.onNodeWithTag(BookGroupTags.AS_FOUND).assertIsNotEnabled()
    }

    @Test fun `with shelves the gear has no Folders entry`() {
        assertFalse(GearEntry.Folders in gearSections(false, true, false, false, shelved = true).mine)
        assertEquals(GearEntry.Folders, gearSections(false, true, false, false).mine.first())
    }
}
