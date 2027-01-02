package app.moreader.ui

import androidx.compose.foundation.layout.Column
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.getBoundsInRoot
import androidx.compose.ui.test.getUnclippedBoundsInRoot
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToIndex
import androidx.paging.LoadState
import androidx.paging.LoadStates
import androidx.paging.PagingData
import androidx.paging.compose.collectAsLazyPagingItems
import app.moreader.R
import app.moreader.data.library.LibrarySort
import app.moreader.data.library.SortValues
import app.moreader.data.model.Contributor
import app.moreader.data.model.ContributorRole
import app.moreader.data.model.ItemKind
import app.moreader.data.model.WorkSummary
import app.moreader.data.phone.PhoneIds
import app.moreader.support.PlainTestApplication
import app.moreader.support.string
import app.moreader.ui.library.LibraryContent
import app.moreader.ui.library.LibraryTags
import app.moreader.ui.library.LocalBooksContent
import app.moreader.ui.library.MixEntry
import app.moreader.ui.library.Selection
import app.moreader.ui.library.SelectionMenu
import app.moreader.ui.library.SelectionTags
import app.moreader.ui.library.mixEntries
import app.moreader.ui.phone.PhoneBadgeTags
import app.moreader.ui.theme.MoreaderTheme
import kotlinx.coroutines.flow.MutableStateFlow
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

/** The books from this phone in the Library (ADR 0024): the mix, the badge, "+". */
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
                onContinue = {},
                onContinueOther = { _, _ -> },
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
        val titles = listOf("Dune", "Emma", "Zorro").map { SortValues(0, it) }
        val books = phone
        val sort = LibrarySort.DEFAULT

        val partial = mixEntries(titles, books, sort, complete = false)
        assertEquals(listOf(-1L, null, null, -2L, null), partial.map { it.phone?.id })
        assertEquals("the one that sorts last waits for the end of the list", 5, partial.size)
        assertEquals(6, mixEntries(titles, books, sort, complete = true).size)
        assertEquals(books.map { MixEntry(-1, it) }, mixEntries(emptyList(), books, sort, complete = true))
        assertEquals(titles.indices.map { MixEntry(it) }, mixEntries(titles, emptyList(), sort, complete = true))
    }

    @Test fun `the menu adds books`() {
        var added = 0
        rule.setContent {
            MoreaderTheme {
                SelectionMenu(Selection(), null, false, false, {}, {}, {}, {}, {}, {}, {}, onAddBooks = { added++ })
            }
        }

        rule.onNodeWithTag(SelectionTags.MENU).performClick()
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

    // ---- the grid while the server's list changes under the phone books ----

    private fun serverBooks(count: Int) = (1..count).map { summary(it.toLong(), "Book %03d".format(it)) }

    @Test fun `On this phone has the line above its books, and none when there are none`() {
        var books by mutableStateOf(listOf(summary(5, "Downloaded")))
        rule.setContent {
            MoreaderTheme {
                LocalBooksContent(books, false, null, {}, heading = { Text("All books here") })
            }
        }
        val line = rule.onNodeWithText("All books here").getBoundsInRoot()
        assertTrue(line.bottom <= rule.onNodeWithTag("work-5").getBoundsInRoot().top)
        books = emptyList()
        rule.onNodeWithText("All books here").assertDoesNotExist()
    }

    @Test fun `a grid that is at its top stays there when server books land above the first phone book`() {
        // Phone books first (the server has not answered), then a page of the server's lands above them.
        val flow = MutableStateFlow(PagingData.empty<WorkSummary>(sourceLoadStates = LoadStates(LoadState.Loading, loaded, loaded)))
        rule.setContent {
            MoreaderTheme {
                LibraryContent(
                    works = flow.collectAsLazyPagingItems(),
                    continueItems = emptyList(),
                    filtering = false,
                    selectedWorkId = null,
                    onRefresh = {},
                    onOpenWork = {},
                    onContinue = {},
                    onContinueOther = { _, _ -> },
                    phoneBooks = listOf(summary(-1, "Zebra"), summary(-2, "Zulu")),
                )
            }
        }
        rule.onNodeWithText("Zebra").assertIsDisplayed()

        flow.value = PagingData.from(serverBooks(12), LoadStates(loaded, loaded, loaded))
        rule.waitForIdle()

        rule.onNodeWithTag("work-1").assertIsDisplayed()
        rule.onNodeWithText("Book 001").assertIsDisplayed()
    }

    @Test fun `a refresh that shrinks the list from 200 to 40 does not break the grid`() {
        val flow = MutableStateFlow(PagingData.from(serverBooks(200), LoadStates(loaded, loaded, loaded)))
        rule.setContent {
            MoreaderTheme {
                LibraryContent(
                    works = flow.collectAsLazyPagingItems(),
                    continueItems = emptyList(),
                    filtering = false,
                    selectedWorkId = null,
                    onRefresh = {},
                    onOpenWork = {},
                    onContinue = {},
                    onContinueOther = { _, _ -> },
                    phoneBooks = listOf(summary(-1, "Book 150 on the phone"), summary(-2, "Book 190 on the phone")),
                )
            }
        }
        rule.onNodeWithTag("work-1").assertIsDisplayed()
        // Scrolled far down, where the books that are about to go are.
        rule.onNodeWithTag(LibraryTags.GRID).performScrollToIndex(150)

        flow.value = PagingData.from(serverBooks(40), LoadStates(loaded, loaded, loaded))
        rule.waitForIdle()

        rule.onNodeWithTag(LibraryTags.GRID).assertIsDisplayed()
        rule.onNodeWithTag(LibraryTags.GRID).performScrollToIndex(41)
        rule.onNodeWithText("Book 190 on the phone").assertIsDisplayed()
    }
}
