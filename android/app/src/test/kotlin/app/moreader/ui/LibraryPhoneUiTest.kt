package app.moreader.ui

import androidx.compose.foundation.layout.Column
import androidx.compose.runtime.Composable
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.getUnclippedBoundsInRoot
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.paging.LoadState
import androidx.paging.LoadStates
import androidx.paging.PagingData
import androidx.paging.compose.collectAsLazyPagingItems
import app.moreader.R
import app.moreader.data.model.Contributor
import app.moreader.data.model.ContributorRole
import app.moreader.data.model.ItemKind
import app.moreader.data.model.WorkSummary
import app.moreader.data.phone.PhoneIds
import app.moreader.support.PlainTestApplication
import app.moreader.support.string
import app.moreader.ui.library.AddBooksButton
import app.moreader.ui.library.LibraryContent
import app.moreader.ui.library.LibraryTags
import app.moreader.ui.library.LibraryTop
import app.moreader.ui.library.LibraryView
import app.moreader.ui.library.LocalBooksContent
import app.moreader.ui.library.MixEntry
import app.moreader.ui.library.mixEntries
import app.moreader.ui.phone.PhoneBadgeTags
import app.moreader.ui.theme.MoreaderTheme
import kotlinx.coroutines.flow.flowOf
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

private fun summary(
    id: Long,
    title: String,
) = WorkSummary(
    id,
    title,
    null,
    listOf(Contributor(1, "Someone", ContributorRole.Author)),
    null,
    listOf(ItemKind.Epub),
    false,
    null,
    null,
    null,
)

/** The books from this phone in the Library (ADR 0024): the chip, the mix, the badge, "+". */
@Config(application = PlainTestApplication::class, qualifiers = "w411dp-h891dp")
@RunWith(RobolectricTestRunner::class)
class LibraryPhoneUiTest {
    @Suppress("DEPRECATION")
    @get:Rule
    val rule = createComposeRule()

    private val opened = mutableListOf<Long>()
    private val server = listOf(summary(1, "Dune"), summary(2, "Emma"), summary(3, "Zorro"))
    private val phone = listOf(summary(-1, "Beowulf"), summary(-2, "Frankenstein"), summary(-3, "Zzz last"))

    private val loaded = LoadState.NotLoading(endOfPaginationReached = true)

    @Composable
    private fun Books(
        data: PagingData<WorkSummary> = PagingData.from(server, LoadStates(loaded, loaded, loaded)),
        phoneBooks: List<WorkSummary> = phone,
    ) {
        val works = flowOf(data).collectAsLazyPagingItems()
        MoreaderTheme {
            LibraryContent(
                works = works,
                continueItems = emptyList(),
                filtering = false,
                selectedWorkId = null,
                onRefresh = {},
                onOpenWork = { opened += it },
                phoneBooks = phoneBooks,
            )
        }
    }

    /** The cards in reading order: top to bottom, left to right. */
    private fun order(vararg ids: Long) =
        ids.sortedWith(
            compareBy(
                { rule.onNodeWithTag("work-$it").getUnclippedBoundsInRoot().top },
                { rule.onNodeWithTag("work-$it").getUnclippedBoundsInRoot().left },
            ),
        )

    @Test fun `phone books stand among the server's by title, marked with the badge`() {
        rule.setContent { Books() }

        assertEquals(listOf(-1L, 1L, 2L, -2L, 3L, -3L), order(1, 2, 3, -1, -2, -3))
        assertEquals(3, rule.onAllNodesWithTag(PhoneBadgeTags.BADGE, useUnmergedTree = true).fetchSemanticsNodes().size)
        rule.onNodeWithTag("work-1").assertIsDisplayed()
    }

    @Test fun `a tap on a phone book opens it by its own id`() {
        rule.setContent { Books() }

        rule.onNodeWithTag("work-${-2}").performClick()

        assertEquals(listOf(-2L), opened)
    }

    @Test fun `phone books show while the server's list is still loading`() {
        val loading = LoadStates(LoadState.Loading, loaded, loaded)
        rule.setContent { Books(PagingData.empty(sourceLoadStates = loading)) }

        rule.onNodeWithText("Frankenstein").assertIsDisplayed()
        assertEquals(3, rule.onAllNodesWithTag(PhoneBadgeTags.BADGE, useUnmergedTree = true).fetchSemanticsNodes().size)
    }

    @Test fun `the mix rule puts a phone book before the first later title, and the last ones at the end of the list`() {
        val titles = listOf("Dune", "Emma", "Zorro")
        val books = phone

        val partial = mixEntries(titles, books, complete = false)
        assertEquals(listOf(-1L, null, null, -2L, null), partial.map { it.phone?.id })
        assertEquals("the one that sorts last waits for the end of the list", 5, partial.size)
        assertEquals(6, mixEntries(titles, books, complete = true).size)
        assertEquals(books.map { MixEntry(-1, it) }, mixEntries(emptyList(), books, complete = true))
        assertEquals(titles.indices.map { MixEntry(it) }, mixEntries(titles, emptyList(), complete = true))
    }

    @Test fun `the On this phone chip is there for the Books view, and switches`() {
        var on = false
        rule.setContent {
            MoreaderTheme {
                LibraryTop(
                    view = LibraryView.Books,
                    onViewChange = {},
                    query = "",
                    onQueryChange = {},
                    kind = null,
                    onKindChange = {},
                    onPhone = on,
                    onPhoneChange = { on = it },
                )
            }
        }

        rule.onNodeWithText(string(R.string.phone_chip)).assertIsDisplayed()
        rule.onNodeWithTag(LibraryTags.ON_PHONE).performClick()
        assertTrue(on)
    }

    @Test fun `the chip is left out of the other views`() {
        rule.setContent {
            MoreaderTheme {
                LibraryTop(LibraryView.Series, {}, "", {}, null, {}, onPhone = false, onPhoneChange = null)
            }
        }

        rule.onNodeWithTag(LibraryTags.ON_PHONE).assertDoesNotExist()
    }

    @Test fun `the plus in the top row adds books`() {
        var added = 0
        rule.setContent { MoreaderTheme { Column { AddBooksButton { added++ } } } }

        rule.onNodeWithTag(LibraryTags.ADD_BOOKS).performClick()

        assertEquals(1, added)
    }

    @Test fun `the phone list says what is empty, and badges only the phone's own`() {
        rule.setContent {
            MoreaderTheme {
                Column {
                    LocalBooksContent(listOf(summary(5, "Downloaded"), summary(-4, "Added")), false, null, { opened += it })
                }
            }
        }

        rule.onNodeWithText("Downloaded").assertIsDisplayed()
        assertEquals(1, rule.onAllNodesWithTag(PhoneBadgeTags.BADGE, useUnmergedTree = true).fetchSemanticsNodes().size)
    }

    @Test fun `an empty phone list says how to fill it`() {
        rule.setContent { MoreaderTheme { LocalBooksContent(emptyList(), false, null, {}) } }

        rule.onNodeWithText(string(R.string.phone_empty_title)).assertIsDisplayed()
    }

    @Test fun `a search that finds nothing says so`() {
        rule.setContent { MoreaderTheme { LocalBooksContent(emptyList(), true, null, {}) } }

        rule.onNodeWithText(string(R.string.library_empty_search_title)).assertIsDisplayed()
    }

    @Test fun `phone ids are not work ids`() {
        assertTrue(phone.all { PhoneIds.isPhone(it.id) })
        assertTrue(server.none { PhoneIds.isPhone(it.id) })
    }
}
