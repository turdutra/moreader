package app.moreader.ui

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import app.moreader.R
import app.moreader.data.model.ItemKind
import app.moreader.data.model.ReadStatus
import app.moreader.data.model.ReadingDirection
import app.moreader.data.model.SeriesDetail
import app.moreader.data.model.SeriesSummary
import app.moreader.data.model.SeriesVolume
import app.moreader.data.repo.LoadError
import app.moreader.support.string
import app.moreader.ui.series.SeriesDetailScreen
import app.moreader.ui.series.SeriesDetailState
import app.moreader.ui.series.SeriesListScreen
import app.moreader.ui.series.SeriesListState
import app.moreader.ui.series.SeriesTags
import app.moreader.ui.theme.MoreaderTheme
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@Config(qualifiers = "w411dp-h891dp")
@RunWith(RobolectricTestRunner::class)
class SeriesUiTest {
    @Suppress("DEPRECATION")
    @get:Rule
    val rule = createComposeRule()

    private val akira = SeriesSummary(1, "Akira", workCount = 6, finishedCount = 2, coverUrl = null)
    private val berserk = SeriesSummary(2, "Berserk", workCount = 40, finishedCount = 0, coverUrl = null)

    @Test fun `the series grid shows each series with how many you finished`() {
        val opened = mutableListOf<Long>()
        rule.setContent {
            MoreaderTheme {
                SeriesListScreen(SeriesListState(items = listOf(akira, berserk), total = 2, loading = false), {}, { opened += it }, {}, {})
            }
        }
        rule.onNodeWithText("Akira").assertIsDisplayed()
        rule.onNodeWithText(string(R.string.series_read_count, 2, 6)).assertIsDisplayed()
        rule.onNodeWithText("Berserk").assertIsDisplayed()
        rule.onNodeWithTag(SeriesTags.card(2)).performClick()
        assertEquals(listOf(2L), opened)
    }

    @Test fun `typing in the search box reports the query`() {
        var query = ""
        rule.setContent {
            MoreaderTheme {
                SeriesListScreen(
                    SeriesListState(items = listOf(akira), total = 1, loading = false),
                    { query = it },
                    {},
                    {},
                    {},
                )
            }
        }
        rule.onNodeWithTag(SeriesTags.SEARCH).performTextInput("ber")
        assertEquals("ber", query)
    }

    @Test fun `empty, searching and failing states have their own message`() {
        var state by mutableStateOf(SeriesListState(loading = false))
        var retries = 0
        rule.setContent { MoreaderTheme { SeriesListScreen(state, {}, {}, {}, { retries++ }) } }
        rule.onNodeWithText(string(R.string.series_empty_title)).assertIsDisplayed()
        state = SeriesListState(query = "zzz", loading = false)
        rule.onNodeWithText(string(R.string.library_empty_search_title)).assertIsDisplayed()
        state = SeriesListState(loading = false, error = LoadError.Offline)
        rule.onNodeWithText(string(R.string.series_error_title)).assertIsDisplayed()
        rule.onNodeWithText(string(R.string.retry)).performClick()
        assertEquals(1, retries)
    }

    private fun volume(
        id: Long,
        volume: Double?,
        chapter: Double? = null,
        percent: Double? = null,
        status: ReadStatus? = null,
        title: String = "Akira $id",
    ) = SeriesVolume(id, id * 10, title, null, volume, chapter, listOf(ItemKind.Comic), false, status, percent, null)

    private val detail =
        SeriesDetail(
            id = 1,
            name = "Akira",
            workCount = 3,
            finishedCount = 1,
            authors = listOf("Katsuhiro Otomo"),
            genres = listOf("Sci-Fi", "Action"),
            tags = listOf("cyberpunk"),
            ageRating = "Mature",
            readingDirection = ReadingDirection.Rtl,
            coverUrl = null,
            volumes =
                listOf(
                    volume(1, 1.0, percent = 100.0, status = ReadStatus.Finished),
                    volume(2, 2.0, percent = 40.0, status = ReadStatus.Reading),
                    volume(3, 3.0, chapter = 12.0),
                ),
        )

    @Test fun `a series shows its volumes in order with their status, and Continue opens the first unfinished`() {
        val opened = mutableListOf<Long>()
        rule.setContent {
            MoreaderTheme { SeriesDetailScreen(SeriesDetailState(detail, loading = false), {}, {}, { opened += it.workId }) }
        }
        rule.onNodeWithText("Katsuhiro Otomo", substring = true).assertIsDisplayed()
        rule.onNodeWithText("Sci-Fi · Action").assertIsDisplayed()
        rule.onNodeWithText(string(R.string.detail_age_rating, "Mature")).assertIsDisplayed()
        rule.onNodeWithText(string(R.string.direction_rtl), substring = true).assertIsDisplayed()
        rule.onNodeWithText("Vol. 1").assertIsDisplayed()
        rule.onNodeWithText(string(R.string.status_finished)).assertIsDisplayed()
        rule.onNodeWithText("40%").assertIsDisplayed()
        rule.onNodeWithText("Vol. 3 Ch. 12").assertIsDisplayed()

        rule.onNodeWithTag(SeriesTags.CONTINUE).assertIsDisplayed()
        rule.onNodeWithText(string(R.string.series_continue, "Vol. 2")).assertIsDisplayed()
        rule.onNodeWithTag(SeriesTags.CONTINUE).performClick()
        rule.onNodeWithTag(SeriesTags.volume(3)).performClick()
        assertEquals(listOf(2L, 3L), opened)
    }

    @Test fun `a series that was never opened says Start reading`() {
        val fresh = detail.copy(finishedCount = 0, volumes = listOf(volume(1, 1.0), volume(2, 2.0)))
        rule.setContent { MoreaderTheme { SeriesDetailScreen(SeriesDetailState(fresh, loading = false), {}, {}, {}) } }
        rule.onNodeWithText(string(R.string.series_start, "Vol. 1")).assertIsDisplayed()
    }

    @Test fun `a series that cannot be loaded offers a retry`() {
        var retries = 0
        rule.setContent {
            MoreaderTheme { SeriesDetailScreen(SeriesDetailState(null, loading = false, error = LoadError.Offline), {}, { retries++ }, {}) }
        }
        rule.onNodeWithText(string(R.string.retry)).performClick()
        assertEquals(1, retries)
    }
}
