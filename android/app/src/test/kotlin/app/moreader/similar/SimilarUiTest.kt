package app.moreader.similar

import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.UriHandler
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import app.moreader.R
import app.moreader.data.journal.JournalBook
import app.moreader.data.journal.JournalData
import app.moreader.data.journal.JournalRead
import app.moreader.data.journal.buildJournal
import app.moreader.data.model.ReadStatus
import app.moreader.data.repo.SimilarBook
import app.moreader.support.AccountFixture
import app.moreader.support.Broken
import app.moreader.support.FakeServer
import app.moreader.support.detail
import app.moreader.support.services
import app.moreader.support.string
import app.moreader.support.summary
import app.moreader.ui.detail.WorkDetailScreen
import app.moreader.ui.detail.WorkDetailState
import app.moreader.ui.journal.JournalActions
import app.moreader.ui.journal.JournalScreen
import app.moreader.ui.journal.JournalState
import app.moreader.ui.similar.SimilarRow
import app.moreader.ui.similar.SimilarTags
import app.moreader.ui.similar.rememberSimilar
import app.moreader.ui.theme.MoreaderTheme
import kotlinx.coroutines.flow.toList
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@Config(qualifiers = "w411dp-h891dp")
@RunWith(RobolectricTestRunner::class)
class SimilarUiTest {
    // The v2 rule queues coroutine work instead of running it at once; these tests rely on the v1 behaviour.
    @Suppress("DEPRECATION")
    @get:Rule
    val rule = createComposeRule()

    @get:Rule val files = TemporaryFolder()

    private val own = SimilarBook(workId = 2, title = "Emma")
    private val other =
        SimilarBook(
            externalId = 50,
            title = "Elsewhere",
            authors = listOf("A. Writer"),
            year = 1888,
            description = "A long tale.",
            url = "https://hardcover.app/books/x",
        )

    @Test fun `a manga suggestion is seen on AniList, apart from the book with the same number`() {
        val manga = other.copy(provider = "anilist", title = "Monster", url = "https://anilist.co/manga/50")
        rule.setContent { MoreaderTheme { SimilarRow("Similar books", listOf(other.copy(provider = "hardcover"), manga), {}) } }
        rule.onNodeWithTag(SimilarTags.book(manga)).performClick()
        rule.onNodeWithText("See on AniList").assertExists()
        rule.onNodeWithText("See on Hardcover").assertDoesNotExist()
    }

    @Test fun `the book page shows the row, opens a library book and a sheet for another`() {
        val opened = mutableListOf<Long>()
        val links = mutableListOf<String>()
        val uris =
            object : UriHandler {
                override fun openUri(uri: String) {
                    links += uri
                }
            }
        rule.setContent {
            CompositionLocalProvider(LocalUriHandler provides uris) {
                MoreaderTheme {
                    WorkDetailScreen(
                        WorkDetailState(detail(summary(id = 5, title = "Dune")), false),
                        {},
                        onBack = {},
                        similar = listOf(own, other),
                        onOpenSimilar = { opened += it },
                    )
                }
            }
        }
        rule.onNodeWithText(string(R.string.similar_books)).performScrollTo().assertIsDisplayed()
        rule.onNodeWithTag(SimilarTags.book(own)).performScrollTo().performClick()
        assertEquals(listOf(2L), opened)
        rule.onNodeWithText(string(R.string.not_in_library)).assertIsDisplayed()
        rule.onNodeWithTag(SimilarTags.book(other)).performScrollTo().performClick()
        rule.onNodeWithText("A. Writer").assertIsDisplayed()
        rule.onNodeWithText("1888").assertIsDisplayed()
        rule.onNodeWithText("A long tale.").performScrollTo().assertIsDisplayed()
        rule.onNodeWithTag(SimilarTags.SEE).performScrollTo().performClick()
        assertEquals(listOf("https://hardcover.app/books/x"), links)
    }

    @Test fun `without books there is no row`() {
        rule.setContent { MoreaderTheme { SimilarRow("Similar books", emptyList(), {}) } }
        rule.onNodeWithTag(SimilarTags.ROW).assertDoesNotExist()
        rule.onNodeWithText("Similar books").assertDoesNotExist()
    }

    @Test fun `the Journal shows For you with the liked book`() {
        val books = mapOf(1L to JournalBook(1, "Book 1"))
        val journal = buildJournal(listOf(JournalRead(1, 1, ReadStatus.Reading)), emptyMap(), books::getValue)
        val data = JournalData(journal, emptyList(), books)
        rule.setContent {
            MoreaderTheme {
                JournalScreen(
                    JournalState(data = data, year = 2026),
                    JournalActions(),
                    forYou = listOf(own.copy(because = "Persuasion")),
                )
            }
        }
        rule.onNodeWithText(string(R.string.for_you)).assertIsDisplayed()
        rule.onNodeWithText(string(R.string.because_you_liked, "Persuasion")).assertIsDisplayed()
    }

    @Test fun `offline the kept answer is shown`() {
        val fake = FakeServer().start()
        val account = AccountFixture(fake, files.root)
        try {
            fake.json("GET", "/api/v1/works/1/similar", SimilarJson.answer(SimilarJson.work(2, "Emma")))
            val services = account.services()
            var books = emptyList<SimilarBook>()
            runBlocking {
                app.moreader.data.repo
                    .SimilarRepository(account.api, account.db.journal(), account.mappers, 1, 7)
                    .books(1)
                    .toList()
            }
            fake.broken = Broken.Closed
            rule.setContent {
                books = rememberSimilar(services, 1)
                MoreaderTheme { SimilarRow("Similar books", books, {}) }
            }
            rule.waitUntil(5_000) { books.isNotEmpty() }
            rule.onNodeWithText("Emma").assertIsDisplayed()
        } finally {
            account.close()
            fake.stop()
        }
    }

    @Test fun `opened again, the row is there in the first frame`() {
        val fake = FakeServer().start()
        val account = AccountFixture(fake, files.root)
        try {
            fake.json("GET", "/api/v1/works/1/similar", SimilarJson.answer(SimilarJson.work(2, "Emma")))
            val services = account.services()
            var open by mutableStateOf(true)
            val frames = mutableListOf<Int>()
            rule.setContent { if (open) frames += rememberSimilar(services, 1).size }
            rule.waitUntil(5_000) { frames.last() == 1 }
            rule.runOnIdle { open = false }
            rule.runOnIdle {
                frames.clear()
                open = true
            }
            rule.waitForIdle()
            rule.waitUntil(5_000) { frames.isNotEmpty() }
            assertEquals(1, frames.first())
        } finally {
            account.close()
            fake.stop()
        }
    }
}
