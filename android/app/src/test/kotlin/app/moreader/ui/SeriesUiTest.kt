package app.moreader.ui

import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.UriHandler
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.hasAnyDescendant
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextInput
import app.moreader.R
import app.moreader.data.model.ItemKind
import app.moreader.data.model.MetadataSource
import app.moreader.data.model.ReadStatus
import app.moreader.data.model.ReadingDirection
import app.moreader.data.model.SeriesCompleteness
import app.moreader.data.model.SeriesDetail
import app.moreader.data.model.SeriesSummary
import app.moreader.data.model.SeriesVolume
import app.moreader.data.repo.LoadError
import app.moreader.data.repo.PhoneCopies
import app.moreader.data.repo.SimilarBook
import app.moreader.support.string
import app.moreader.ui.common.LocalOnPhoneOnly
import app.moreader.ui.common.LocalSeriesOnPhoneOnly
import app.moreader.ui.common.TagChipTags
import app.moreader.ui.phone.LocalPhoneCopies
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
        for (chip in listOf("Sci-Fi", "Action", "cyberpunk")) rule.onNodeWithText(chip).assertIsDisplayed()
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

    @Test fun `the tags of a series are the chips of a book, folded when there are many`() {
        val genres = mutableListOf<String>()
        val many = detail.copy(genres = listOf("fantasy", "horror"), tags = (1..9).map { "tag $it" } + "Fantasy")
        rule.setContent {
            MoreaderTheme { SeriesDetailScreen(SeriesDetailState(many, loading = false), {}, {}, {}, onGenre = { genres += it }) }
        }
        // The genre in words, once.
        rule.onNodeWithText(string(R.string.genre_fantasy)).performClick()
        assertEquals(listOf("fantasy"), genres)
        rule.onNodeWithText("tag 6").assertExists()
        rule.onNodeWithText("tag 7").assertDoesNotExist()
        rule.onNodeWithTag(TagChipTags.MORE).assertTextEquals("+3").performClick()
        rule.onNodeWithText("tag 9").assertExists()
        rule.onNodeWithTag(TagChipTags.MORE).assertDoesNotExist()
    }

    @Test fun `a volume on the phone has a mark that says how it is there`() {
        rule.setContent {
            CompositionLocalProvider(LocalPhoneCopies provides PhoneCopies(downloaded = setOf(1), temporary = setOf(2))) {
                MoreaderTheme { SeriesDetailScreen(SeriesDetailState(detail, loading = false), {}, {}, {}) }
            }
        }
        rule.onAllNodesWithContentDescription(string(R.string.download_action_done)).assertCountEquals(1)
        rule.onAllNodesWithContentDescription(string(R.string.phone_temporary)).assertCountEquals(1)
    }

    @Test fun `similar books come after the volumes and open`() {
        val opened = mutableListOf<Long>()
        rule.setContent {
            MoreaderTheme {
                SeriesDetailScreen(
                    SeriesDetailState(detail, loading = false),
                    {},
                    {},
                    {},
                    similar = listOf(SimilarBook(workId = 9, title = "Vagabond")),
                    onOpenSimilar = { opened += it },
                )
            }
        }
        rule.onNodeWithTag(SeriesTags.VOLUMES).performScrollToNode(hasText("Vagabond"))
        rule.onNodeWithText("Vagabond").performClick()
        assertEquals(listOf(9L), opened)
    }

    @Test fun `offline, a series with nothing on the phone and a volume that is not there are marked`() {
        val series = listOf(SeriesSummary(1, "Akira", 3, 1, null), SeriesSummary(2, "Berserk", 2, 0, null))
        val away = string(R.string.not_on_phone)
        var page by mutableStateOf(false)
        rule.setContent {
            CompositionLocalProvider(LocalOnPhoneOnly provides setOf(2L), LocalSeriesOnPhoneOnly provides setOf(1L)) {
                MoreaderTheme {
                    if (page) {
                        SeriesDetailScreen(SeriesDetailState(detail, loading = false), {}, {}, {})
                    } else {
                        SeriesListScreen(SeriesListState(items = series, loading = false, total = 2), {}, {}, {}, {})
                    }
                }
            }
        }
        rule.onNodeWithTag(SeriesTags.card(2)).assert(hasAnyDescendant(hasText(away, substring = true)) or hasText(away, substring = true))
        rule.onAllNodesWithText(away, substring = true).assertCountEquals(1)

        page = true
        // Volumes 1 and 3 are not here, volume 2 is.
        rule.onNodeWithText("40%").assertExists()
        rule.onAllNodesWithText(away).assertCountEquals(2)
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

    @Test fun `a manga series shows its description, year and credit, and Identify in its menu`() {
        val identified = mutableListOf<Long>()
        val links = mutableListOf<String>()
        val uris =
            object : UriHandler {
                override fun openUri(uri: String) {
                    links += uri
                }
            }
        val manga =
            detail.copy(
                description = "Neo-Tokyo, after the war.",
                publishedYear = 1982,
                source = MetadataSource("AniList", "https://anilist.co/manga/1"),
            )
        rule.setContent {
            CompositionLocalProvider(LocalUriHandler provides uris) {
                MoreaderTheme {
                    SeriesDetailScreen(
                        SeriesDetailState(manga, loading = false, identifyWorkId = 1),
                        {},
                        {},
                        {},
                        onIdentify = { identified += it },
                    )
                }
            }
        }
        rule.onNodeWithText("Neo-Tokyo, after the war.").assertIsDisplayed()
        rule.onNodeWithText("1982").assertIsDisplayed()
        rule.onNodeWithText("From AniList").performClick()
        assertEquals(listOf("https://anilist.co/manga/1"), links)
        rule.onNodeWithTag(SeriesTags.MENU).performClick()
        rule.onNodeWithTag(SeriesTags.IDENTIFY).performClick()
        assertEquals(listOf(1L), identified)
    }

    @Test fun `without the permission a series has no menu`() {
        rule.setContent { MoreaderTheme { SeriesDetailScreen(SeriesDetailState(detail, loading = false), {}, {}, {}, onIdentify = {}) } }
        rule.onNodeWithTag(SeriesTags.MENU).assertDoesNotExist()
    }

    @Test fun `a series says in one line what is missing`() {
        val line =
            SeriesCompleteness(
                missing = listOf("5", "7–9"),
                status = "finished",
                totalVolumes = 14,
                unit = "volume",
                have = 10,
            )
        var shown by mutableStateOf(detail.copy(completeness = line))
        rule.setContent { MoreaderTheme { SeriesDetailScreen(SeriesDetailState(shown, loading = false), {}, {}, {}) } }
        rule.onNodeWithTag(SeriesTags.COMPLETENESS).assertTextEquals("10 of 14 volumes · missing 5 and 7–9 · finished")
        // Books: only what is missing.
        shown = detail.copy(completeness = SeriesCompleteness(missing = listOf("2"), unit = "book", have = 2))
        rule.onNodeWithTag(SeriesTags.COMPLETENESS).assertTextEquals("missing 2")
        // Offline, and with an older server, there is nothing.
        shown = detail
        rule.onNodeWithTag(SeriesTags.COMPLETENESS).assertDoesNotExist()
    }

    @Test fun `a volume that holds a range shows both ends`() {
        val range = detail.copy(volumes = listOf(detail.volumes.first().copy(volumeNumber = 1.0, volumeEnd = 3.0)))
        rule.setContent { MoreaderTheme { SeriesDetailScreen(SeriesDetailState(range, loading = false), {}, {}, {}) } }
        rule.onNodeWithText("Vol. 1–3").assertIsDisplayed()
    }
}
