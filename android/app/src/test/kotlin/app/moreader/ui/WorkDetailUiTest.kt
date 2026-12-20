package app.moreader.ui

import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import app.moreader.R
import app.moreader.data.model.Contributor
import app.moreader.data.model.ContributorRole
import app.moreader.data.model.ItemKind
import app.moreader.data.model.ReadStatus
import app.moreader.data.model.SeriesRef
import app.moreader.data.model.WorkItem
import app.moreader.data.repo.LoadError
import app.moreader.support.detail
import app.moreader.support.string
import app.moreader.support.summary
import app.moreader.ui.detail.WorkDetailScreen
import app.moreader.ui.detail.WorkDetailState
import app.moreader.ui.theme.MoreaderTheme
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

// A tall phone: the default Robolectric screen is too small to show a whole form.
@Config(qualifiers = "w411dp-h891dp")
@RunWith(RobolectricTestRunner::class)
class WorkDetailUiTest {
    // The v2 rule queues coroutine work instead of running it at once; these tests rely on the v1 behaviour.
    @Suppress("DEPRECATION")
    @get:Rule
    val rule = createComposeRule()

    private val book =
        summary(
            id = 5,
            title = "Dune",
            series = SeriesRef(3, "Dune Chronicles", 1.0),
            rating = 9,
            status = ReadStatus.Reading,
            contributors =
                listOf(
                    Contributor(1, "Frank Herbert", ContributorRole.Author),
                    Contributor(2, "Scott Brick", ContributorRole.Narrator),
                    Contributor(3, "A. Translator", ContributorRole.Translator),
                ),
        )
    private val items =
        listOf(
            WorkItem(10, 1, ItemKind.Epub, 1, false, 0, null, 612),
            WorkItem(11, 1, ItemKind.Audio, 14, false, 0, 7380.0, null),
        )

    @Test fun `shows title, credits, series, rating, status, description and formats`() {
        rule.setContent {
            MoreaderTheme { WorkDetailScreen(WorkDetailState(detail(book, items = items), false), {}, onBack = {}) }
        }
        rule.onNodeWithText("Dune").assertIsDisplayed()
        rule.onNodeWithText(string(R.string.detail_authors, "Frank Herbert")).assertIsDisplayed()
        rule.onNodeWithText(string(R.string.detail_narrators, "Scott Brick")).assertIsDisplayed()
        rule.onNodeWithText(string(R.string.detail_translators, "A. Translator")).assertIsDisplayed()
        rule.onNodeWithText(string(R.string.detail_series, "Dune Chronicles", "1")).assertIsDisplayed()
        rule.onNodeWithContentDescription(string(R.string.detail_rating_description, "4.5")).assertIsDisplayed()
        rule.onNodeWithText(string(R.string.status_reading)).assertIsDisplayed()
        rule.onNodeWithText("A long story.").assertIsDisplayed()
        // The formats are below the fold of the scrolling page: they exist, scrolling shows them.
        rule.onNodeWithText("612 pages · 1 file").performScrollTo().assertIsDisplayed()
        rule.onNodeWithText("2 h 03 min · 14 files").performScrollTo().assertIsDisplayed()
    }

    @Test fun `the back button is shown on a phone and calls back`() {
        var backs = 0
        rule.setContent {
            MoreaderTheme { WorkDetailScreen(WorkDetailState(detail(book), false), {}, onBack = { backs++ }) }
        }
        rule.onNodeWithContentDescription(string(R.string.back)).performClick()
        assertEquals(1, backs)
    }

    @Test fun `no back button in the tablet pane`() {
        rule.setContent {
            MoreaderTheme { WorkDetailScreen(WorkDetailState(detail(book), false), {}, onBack = null) }
        }
        rule.onNodeWithContentDescription(string(R.string.back)).assertDoesNotExist()
    }

    @Test fun `without anything cached it shows progress, then an error with retry`() {
        var retries = 0
        var state by androidx.compose.runtime.mutableStateOf(WorkDetailState())
        rule.setContent { MoreaderTheme { WorkDetailScreen(state, { retries++ }, onBack = {}) } }
        rule.onNodeWithText(string(R.string.error_unexpected)).assertDoesNotExist()
        state = WorkDetailState(null, false, LoadError.Offline)
        rule.onNodeWithText(string(R.string.error_offline)).assertIsDisplayed()
        rule.onNodeWithText(string(R.string.retry)).performClick()
        assertEquals(1, retries)
    }

    @Test fun `a failed refresh keeps the cached detail and says so`() {
        rule.setContent {
            MoreaderTheme { WorkDetailScreen(WorkDetailState(detail(book), false, LoadError.Offline), {}, onBack = {}) }
        }
        rule.onNodeWithText("Dune").assertIsDisplayed()
        rule.onNodeWithText(string(R.string.detail_refresh_failed)).assertIsDisplayed()
    }

    @Test fun `half a star and whole stars are written out`() {
        assertEquals(
            "★★★★½",
            app.moreader.ui.common
                .ratingStars(9),
        )
        assertEquals(
            "4.5",
            app.moreader.ui.common
                .ratingText(9),
        )
        assertEquals(
            "★★★★★",
            app.moreader.ui.common
                .ratingStars(10),
        )
        assertEquals(
            "5",
            app.moreader.ui.common
                .ratingText(10),
        )
        assertEquals(
            "½",
            app.moreader.ui.common
                .ratingStars(1),
        )
    }
}
