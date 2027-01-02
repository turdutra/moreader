package app.moreader.ui

import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.UriHandler
import androidx.compose.ui.test.assertHasNoClickAction
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import app.moreader.R
import app.moreader.data.model.Contributor
import app.moreader.data.model.ContributorRole
import app.moreader.data.model.ItemKind
import app.moreader.data.model.ItemProgress
import app.moreader.data.model.MetadataSource
import app.moreader.data.model.ReadStatus
import app.moreader.data.model.ReadingDirection
import app.moreader.data.model.SeriesRef
import app.moreader.data.model.WorkItem
import app.moreader.data.repo.LoadError
import app.moreader.support.detail
import app.moreader.support.string
import app.moreader.support.summary
import app.moreader.ui.common.TagChipTags
import app.moreader.ui.detail.DetailTags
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

    @Test fun `a description from AniList says so and links its page`() {
        val links = mutableListOf<String>()
        val uris =
            object : UriHandler {
                override fun openUri(uri: String) {
                    links += uri
                }
            }
        val manga = detail(book).copy(description = "Neo-Tokyo.", source = MetadataSource("AniList", "https://anilist.co/manga/1"))
        rule.setContent {
            CompositionLocalProvider(LocalUriHandler provides uris) {
                MoreaderTheme { WorkDetailScreen(WorkDetailState(manga, false), {}, onBack = {}) }
            }
        }
        rule.onNodeWithText("From AniList").performScrollTo().performClick()
        assertEquals(listOf("https://anilist.co/manga/1"), links)
    }

    @Test fun `shows title, credits, series, description and the row of buttons`() {
        rule.setContent {
            MoreaderTheme { WorkDetailScreen(WorkDetailState(detail(book, items = items), false), {}, onBack = {}, onRead = {}) }
        }
        rule.onNodeWithText("Dune").assertIsDisplayed()
        rule.onNodeWithText(string(R.string.detail_authors, "Frank Herbert")).assertIsDisplayed()
        rule.onNodeWithText(string(R.string.detail_narrators, "Scott Brick")).assertIsDisplayed()
        rule.onNodeWithText(string(R.string.detail_translators, "A. Translator")).assertIsDisplayed()
        rule.onNodeWithText(string(R.string.detail_series, "Dune Chronicles", "1")).assertIsDisplayed()
        rule.onNodeWithText("A long story.").performScrollTo().assertIsDisplayed()
        rule.onNodeWithTag(DetailTags.read(10)).performScrollTo().assertIsDisplayed()
        rule.onNodeWithTag(DetailTags.CHOOSE).performScrollTo().assertIsDisplayed()
        rule.onNodeWithTag(DetailTags.GEAR).assertIsDisplayed()
    }

    @Test fun `the buttons go on where each was left, and the menu lists all of them with their progress`() {
        val reading = WorkItem(10, 1, ItemKind.Epub, 1, false, 0, null, 612)
        val finished = WorkItem(12, 1, ItemKind.Pdf, 1, false, 0, null, 40)
        val missing = WorkItem(14, 1, ItemKind.Fb2, 1, true, 0, null, null)
        val audio = WorkItem(11, 1, ItemKind.Audio, 14, false, 0, 7380.0, null)
        val opened = mutableListOf<Long>()
        val listened = mutableListOf<Long>()
        rule.setContent {
            MoreaderTheme {
                WorkDetailScreen(
                    WorkDetailState(
                        detail(book, items = listOf(reading, finished, missing, audio)),
                        false,
                        progress =
                            mapOf(
                                10L to ItemProgress(42.4, null, null, updatedAt = 50),
                                12L to ItemProgress(100.0, null, null, updatedAt = 10),
                                11L to ItemProgress(50.4, 3_725.0, null, updatedAt = 40),
                            ),
                    ),
                    {},
                    onBack = {},
                    onRead = { opened += it.id },
                    onListen = { listened += it },
                )
            }
        }
        rule.onNodeWithText(string(R.string.read_at, "42%")).assertIsDisplayed()
        rule.onNodeWithText(string(R.string.action_listen_at, "1:02:05")).assertIsDisplayed()
        rule.onNodeWithTag(DetailTags.read(10)).performClick()
        rule.onNodeWithTag(DetailTags.CHOOSE).performClick()
        rule.onNodeWithText(string(R.string.progress_finished)).assertIsDisplayed()
        rule.onNodeWithText("1:02:05 · 50%").assertIsDisplayed()
        rule.onNodeWithText(string(R.string.work_missing)).assertIsDisplayed()
        rule.onNodeWithTag(DetailTags.format(14)).assertIsNotEnabled()
        rule.onNodeWithTag(DetailTags.format(11)).performClick()
        assertEquals(listOf(10L), opened)
        assertEquals(listOf(11L), listened)
    }

    @Test fun `a tap on the cover opens what the main button opens`() {
        val opened = mutableListOf<Long>()
        val listened = mutableListOf<Long>()
        var progress by mutableStateOf(mapOf(10L to ItemProgress(42.4, null, null, updatedAt = 50)))
        rule.setContent {
            MoreaderTheme {
                WorkDetailScreen(
                    WorkDetailState(detail(book, items = items), false, progress = progress),
                    {},
                    onBack = {},
                    onRead = { opened += it.id },
                    onListen = { listened += it },
                )
            }
        }
        rule.onNodeWithTag(DetailTags.COVER).performClick()
        assertEquals(listOf(10L), opened)
        progress = mapOf(11L to ItemProgress(50.4, 3_725.0, null, updatedAt = 60))
        rule.onNodeWithTag(DetailTags.COVER).performClick()
        assertEquals(listOf(10L), opened)
        assertEquals(listOf(11L), listened)
    }

    @Test fun `the cover of a book whose files are gone opens nothing`() {
        rule.setContent {
            MoreaderTheme {
                WorkDetailScreen(
                    WorkDetailState(detail(book, items = items.map { it.copy(missing = true) }), false),
                    {},
                    onBack = {},
                    onRead = {},
                )
            }
        }
        rule.onNodeWithTag(DetailTags.COVER).assertHasNoClickAction()
    }

    @Test fun `without a reader there is no Read button`() {
        rule.setContent {
            MoreaderTheme {
                WorkDetailScreen(WorkDetailState(detail(book, items = items), false), {}, onBack = {})
            }
        }
        rule.onNodeWithTag(DetailTags.read(10)).assertDoesNotExist()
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
            MoreaderTheme { WorkDetailScreen(WorkDetailState(detail(book), false, LoadError.Unexpected), {}, onBack = {}) }
        }
        rule.onNodeWithText("Dune").assertIsDisplayed()
        rule.onNodeWithText(string(R.string.detail_refresh_failed)).assertIsDisplayed()
    }

    @Test fun `an unreachable server is only the small offline line on a cached detail`() {
        rule.setContent {
            MoreaderTheme { WorkDetailScreen(WorkDetailState(detail(book), false, LoadError.Offline), {}, onBack = {}) }
        }
        rule.onNodeWithText("Dune").assertIsDisplayed()
        rule.onNodeWithText(string(R.string.library_offline)).assertIsDisplayed()
        rule.onNodeWithText(string(R.string.detail_refresh_failed)).assertDoesNotExist()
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

    private val audioItem = WorkItem(11, 1, ItemKind.Audio, 14, false, 0, 7380.0, null)
    private val comicItem = WorkItem(12, 1, ItemKind.Comic, 1, false, 0, null, 180)

    @Test fun `an audiobook offers Listen, or Continue at the saved position`() {
        val listened = mutableListOf<Long>()
        var state by mutableStateOf(WorkDetailState(detail(book, items = listOf(audioItem)), false))
        rule.setContent { MoreaderTheme { WorkDetailScreen(state, {}, onBack = {}, onListen = { listened += it }) } }
        rule.onNodeWithText(string(R.string.action_listen)).performScrollTo().performClick()

        state = state.copy(progress = mapOf(11L to ItemProgress(percent = 50.4, positionSeconds = 3_725.0, page = null)))
        rule.onNodeWithText(string(R.string.action_listen_continue, "1:02:05")).performScrollTo().assertIsDisplayed()
        rule.onNodeWithTag(DetailTags.listen(11)).performScrollTo().performClick()
        assertEquals(listOf(11L, 11L), listened)
    }

    @Test fun `a book with both has a button to read and one to listen, each with its own place`() {
        val listened = mutableListOf<Long>()
        val read = mutableListOf<Long>()
        val ebook = WorkItem(10, 1, ItemKind.Epub, 1, false, 0, null, null)
        val state =
            WorkDetailState(
                detail(book, items = listOf(ebook, audioItem)),
                false,
                progress = mapOf(10L to ItemProgress(29.0, null, null, 5), 11L to ItemProgress(50.4, 3_725.0, null, 9)),
            )
        rule.setContent {
            MoreaderTheme { WorkDetailScreen(state, {}, onBack = {}, onListen = { listened += it }, onRead = { read += it.id }) }
        }
        rule.onNodeWithText("Read · 29%").performScrollTo().performClick()
        rule.onNodeWithText("Listen · 1:02:05").performScrollTo().performClick()
        assertEquals(listOf(10L), read)
        assertEquals(listOf(11L), listened)
    }

    @Test fun `a finished audiobook starts again with Listen`() {
        val state =
            WorkDetailState(detail(book, items = listOf(audioItem)), false, progress = mapOf(11L to ItemProgress(100.0, 7_380.0, null)))
        rule.setContent { MoreaderTheme { WorkDetailScreen(state, {}, onBack = {}) } }
        rule.onNodeWithText(string(R.string.action_listen)).performScrollTo().assertIsDisplayed()
    }

    @Test fun `a missing audiobook cannot be played`() {
        val state = WorkDetailState(detail(book, items = listOf(audioItem.copy(missing = true))), false)
        rule.setContent { MoreaderTheme { WorkDetailScreen(state, {}, onBack = {}) } }
        rule.onNodeWithText(string(R.string.action_listen)).assertDoesNotExist()
        rule.onNodeWithTag(DetailTags.PRIMARY_MISSING).assertIsNotEnabled()
    }

    @Test fun `a comic offers Read`() {
        val read = mutableListOf<Long>()
        val state = WorkDetailState(detail(book, items = listOf(comicItem)), false)
        rule.setContent { MoreaderTheme { WorkDetailScreen(state, {}, onBack = {}, onRead = { read += it.id }) } }
        rule.onNodeWithTag(DetailTags.read(12)).performScrollTo().performClick()
        assertEquals(listOf(12L), read)
    }

    @Test fun `comic details show volume and chapter, reading direction, age rating, genres and tags`() {
        val manga = book.copy(series = SeriesRef(3, "Akira", 2.0), volumeNumber = 2.0, chapterNumber = 10.0)
        val work =
            detail(manga, items = listOf(comicItem)).copy(
                readingDirection = ReadingDirection.Rtl,
                ageRating = "Mature",
                genres = listOf("Sci-Fi", "Action"),
                tags = listOf("cyberpunk", "dystopia"),
            )
        var openedSeries = -1L
        val genres = mutableListOf<String>()
        rule.setContent {
            MoreaderTheme {
                WorkDetailScreen(
                    WorkDetailState(work, false),
                    {},
                    onBack = {},
                    onOpenSeries = { openedSeries = it },
                    onGenre = { genres += it },
                )
            }
        }
        rule.onNodeWithText("Vol. 2 Ch. 10").assertIsDisplayed()
        val about = listOf(string(R.string.detail_age_rating, "Mature"), "en", "1999", string(R.string.direction_rtl))
        rule.onNodeWithTag(DetailTags.ABOUT).assertTextEquals(about.joinToString(" · "))
        for (chip in listOf("Sci-Fi", "Action", "cyberpunk", "dystopia")) rule.onNodeWithText(chip).assertIsDisplayed()
        rule.onNodeWithTag(DetailTags.SERIES).performClick()
        assertEquals(3L, openedSeries)
        rule.onNodeWithTag(TagChipTags.genre("Action")).performScrollTo().performClick()
        assertEquals(listOf("Action"), genres)
    }

    @Test fun `a book without comic metadata shows none of it`() {
        rule.setContent { MoreaderTheme { WorkDetailScreen(WorkDetailState(detail(book, items = items), false), {}, onBack = {}) } }
        rule.onNodeWithText(string(R.string.direction_rtl), substring = true).assertDoesNotExist()
        rule.onNodeWithTag(TagChipTags.ROW).assertDoesNotExist()
        rule.onNodeWithTag(DetailTags.VOLUME).assertDoesNotExist()
    }
}
