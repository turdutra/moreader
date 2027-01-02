package app.moreader.feature.reader

import android.webkit.WebView
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.core.view.allViews
import androidx.fragment.app.FragmentActivity
import app.moreader.feature.reader.locator.BookPosition
import app.moreader.feature.reader.prefs.ReaderFont
import app.moreader.feature.reader.prefs.ReaderPrefs
import app.moreader.feature.reader.prefs.ReaderTheme
import app.moreader.feature.reader.prefs.ReadingFlow
import kotlinx.coroutines.flow.MutableStateFlow
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File

// A tall phone: the default Robolectric screen is too small for the sheets.
@Config(qualifiers = "w411dp-h891dp")
@RunWith(RobolectricTestRunner::class)
class BookReaderTest {
    // The v2 rule queues coroutine work instead of running it at once; these tests rely on the v1 behaviour.
    @Suppress("DEPRECATION")
    @get:Rule
    val rule = createAndroidComposeRule<FragmentActivity>()

    @get:Rule val folder = TemporaryFolder()

    private fun text(id: Int) = rule.activity.getString(id)

    private val epub: File get() = TestFiles.resource("fixtures/mini.epub")

    private var prefs by mutableStateOf(ReaderPrefs())
    private val positions = mutableListOf<BookPosition>()
    private var exits = 0
    private var flushes = 0

    private fun show(
        book: ReaderBook,
        start: BookPosition? = null,
        newer: NewerPosition? = null,
        onNewerAnswer: (Boolean) -> Unit = {},
    ) {
        rule.setContent {
            BookReader(
                book = book,
                start = start,
                prefs = prefs,
                onPrefsChange = { prefs = it },
                onPosition = { positions += it },
                onFlush = { flushes++ },
                onExit = { exits++ },
                newer = newer,
                onNewerAnswer = onNewerAnswer,
            )
        }
    }

    @Test fun `an epub opens in the reader with its title, contents and bars`() {
        show(ReaderBook(epub, BookFormat.Epub, "Mini Book"), start = TestFiles.locator("web-epub-cfi"))
        rule.waitUntil(10_000) { rule.onAllNodesWithTagSafe(ReaderTags.TOP_BAR) }
        rule.onNodeWithTag(ReaderTags.TOP_BAR).assertIsDisplayed()
        rule.onNodeWithText("Mini Book").assertIsDisplayed()
        rule.onNodeWithTag(ReaderTags.BOTTOM_BAR).assertIsDisplayed()
        rule.onNodeWithTag(ReaderTags.SLIDER).assertIsDisplayed()
        // The book was opened by Readium: its table of contents appears in the contents sheet.
        rule.waitUntil(10_000) { rule.onAllNodesWithTagSafe(ReaderTags.CONTENTS) }
        rule.onNodeWithTag(ReaderTags.CONTENTS).performClick()
        rule.waitUntil(10_000) { rule.onAllNodesWithTextSafe("Chapter 2") }
        rule.onNodeWithText("Chapter 1").assertIsDisplayed()
        rule.onNodeWithText("Chapter 3").assertIsDisplayed()
        assertTrue("no error: ${rule.onAllNodesWithTagSafe(ReaderTags.ERROR)}", !rule.onAllNodesWithTagSafe(ReaderTags.ERROR))
    }

    @Test fun `the book waits until it is known which fonts there are, for it would open again for them`() {
        var fonts by mutableStateOf(OwnFonts(known = false))
        rule.setContent {
            BookReader(
                book = ReaderBook(epub, BookFormat.Epub, "Mini Book"),
                start = null,
                prefs = prefs,
                onPrefsChange = { prefs = it },
                onPosition = { positions += it },
                onFlush = { flushes++ },
                onExit = { exits++ },
                ownFonts = fonts,
            )
        }
        rule.waitForIdle()

        fun views() = rule.activity.window.decorView.allViews
            .count { it is WebView }
        Thread.sleep(500)
        rule.waitForIdle()
        assertEquals(0, views())
        fonts = OwnFonts()
        rule.waitUntil(10_000) { views() > 0 }
    }

    @Test fun `a file that is not a book shows why, and back leaves`() {
        val junk = folder.newFile("junk.epub").apply { writeText("not a zip") }
        show(ReaderBook(junk, BookFormat.Epub, "Junk"))
        rule.waitUntil(10_000) { rule.onAllNodesWithTagSafe(ReaderTags.ERROR) }
        rule.onNodeWithTag(ReaderTags.ERROR).assertIsDisplayed()
        rule.onNodeWithText(text(R.string.reader_error_title)).assertIsDisplayed()
        rule.onNodeWithTag(ReaderTags.BACK).performClick()
        assertEquals(1, exits)
    }

    @Test fun `the settings sheet changes the preferences`() {
        show(ReaderBook(epub, BookFormat.Epub, "Mini Book"))
        rule.waitUntil(10_000) { rule.onAllNodesWithTagSafe(ReaderTags.SETTINGS) }
        rule.onNodeWithTag(ReaderTags.SETTINGS).performClick()
        rule.onNodeWithTag(ReaderSettingsTags.theme(ReaderTheme.Sepia)).performClick()
        assertEquals(ReaderTheme.Sepia, prefs.theme)
        rule.onNodeWithTag(ReaderSettingsTags.FONT_LARGER).performClick()
        assertEquals(110, prefs.fontPercent)
        rule.onNodeWithTag(ReaderSettingsTags.font(ReaderFont.Dyslexic)).performClick() // EPUB offers the dyslexia font
        assertEquals(ReaderFont.Dyslexic, prefs.font)
        rule.onNodeWithTag(ReaderSettingsTags.flow(ReadingFlow.Scrolled)).performClick()
        assertEquals(ReadingFlow.Scrolled, prefs.flow)
        rule.onNodeWithTag(ReaderSettingsTags.PUBLISHER_STYLES).performScrollTo().performClick()
        assertEquals(false, prefs.publisherStyles)
        rule.onNodeWithTag(ReaderSettingsTags.KEEP_SCREEN_ON).performScrollTo().performClick()
        assertEquals(true, prefs.keepScreenOn)
    }

    @Test fun `a newer position from another device is offered by name and the answer goes back`() {
        val answers = mutableListOf<Boolean>()
        show(
            ReaderBook(epub, BookFormat.Epub, "Mini Book"),
            newer = NewerPosition(BookPosition("OEBPS/ch3.xhtml", totalProgression = 0.8), "Kobo Libra"),
            onNewerAnswer = { answers += it },
        )
        rule.waitUntil(10_000) { rule.onAllNodesWithTagSafe(ReaderTags.NEWER_DIALOG) }
        rule.onNodeWithText(rule.activity.getString(R.string.reader_newer_body, "Kobo Libra", 80)).assertIsDisplayed()
        rule.onNodeWithText(text(R.string.reader_newer_keep)).performClick()
        assertEquals(listOf(false), answers)
    }

    @Test fun `a mobi opens the web view reader, which says so when the web view is too old`() {
        // Robolectric has no web view with message-listener support: the screen must explain, not crash.
        val mobi = folder.newFile("book.mobi").apply { writeBytes(byteArrayOf(1, 2, 3)) }
        show(ReaderBook(mobi, BookFormat.Mobi, "A Mobi"))
        rule.waitUntil(10_000) { rule.onAllNodesWithTagSafe(ReaderTags.ERROR) }
        rule.onNodeWithText(text(R.string.reader_error_webview)).assertIsDisplayed()
        rule.onNodeWithText("A Mobi").assertIsDisplayed()
    }

    private fun webViews() = rule.runOnIdle {
        rule.activity.window.decorView.allViews
            .filterIsInstance<WebView>()
            .toList()
    }

    /** Android ends the process that draws the web views: each of them is told, and one that says "no" ends the app. */
    private fun endRenderer() {
        rule.runOnIdle {
            val views = rule.activity.window.decorView.allViews
                .filterIsInstance<WebView>()
                .toList()
            assertTrue("the book has web views", views.isNotEmpty())
            for (view in views) assertTrue("coped with", view.webViewClient.onRenderProcessGone(view, null))
        }
    }

    @Test fun `an epub whose web views are taken away for memory is shown again where it was`() {
        show(ReaderBook(epub, BookFormat.Epub, "Mini Book"))
        rule.waitUntil(10_000) { webViews().isNotEmpty() }
        val before = webViews()
        endRenderer()
        rule.waitUntil(10_000) { webViews().let { now -> now.isNotEmpty() && now.none { it in before } } }
        assertTrue("no error", !rule.onAllNodesWithTagSafe(ReaderTags.ERROR))
        rule.onNodeWithTag(ReaderTags.TOP_BAR).assertIsDisplayed()
    }

    @Test fun `a book is opened once, also when its screen is drawn again with other settings`() {
        rule.setContent {
            BookReader(
                // As the app's screen does: described anew each time.
                book = ReaderBook(epub, BookFormat.Epub, "Mini Book"),
                start = null,
                prefs = prefs,
                onPrefsChange = { prefs = it },
                onPosition = { positions += it },
                onFlush = { flushes++ },
                onExit = { exits++ },
            )
        }
        rule.waitUntil(10_000) { webViews().isNotEmpty() }
        val before = webViews()
        prefs = prefs.copy(theme = ReaderTheme.Sepia)
        rule.waitForIdle()
        rule.waitUntil(10_000) { webViews().isNotEmpty() }
        assertEquals("the same web views", before, webViews())
    }

    @Test fun `a page in a part of the book that has not come says so, and why`() {
        val waits = MutableStateFlow(0)
        val away = MutableStateFlow(false)
        var shown = false
        val arriving =
            object : ArrivingFile {
                override val size = epub.length()
                override val waiting = waits
                override val trouble = away

                override suspend fun <T> withFile(block: suspend (File) -> T): T = block(epub)

                override fun request(spans: List<Span>) = Unit

                override suspend fun await(span: Span) = Unit

                override suspend fun awaitAll() = Unit

                override fun shown() {
                    shown = true
                }
            }
        show(ReaderBook(File(folder.root, "not here yet.epub"), BookFormat.Epub, "Mini Book", arriving = arriving))
        rule.waitUntil(10_000) { webViews().isNotEmpty() }
        rule.onNodeWithTag(ReaderTags.ON_ITS_WAY).assertDoesNotExist()
        waits.value = 2
        rule.waitUntil(5_000) { rule.onAllNodesWithTagSafe(ReaderTags.ON_ITS_WAY) }
        rule.onNodeWithText(text(R.string.reader_rest_coming)).assertIsDisplayed()
        away.value = true
        rule.onNodeWithText(text(R.string.reader_rest_unreachable)).assertIsDisplayed()
        waits.value = 0
        rule.waitUntil(5_000) { !rule.onAllNodesWithTagSafe(ReaderTags.ON_ITS_WAY) }
        assertTrue("no error", !rule.onAllNodesWithTagSafe(ReaderTags.ERROR))
        // Robolectric's web view shows nothing, so nobody may think that a page is there.
        assertEquals(false, shown)
    }

    @Test fun `a book that ends its web views again and again is given up with a reason`() {
        show(ReaderBook(epub, BookFormat.Epub, "Mini Book"))
        repeat(4) {
            var before = emptyList<WebView>()
            rule.waitUntil(10_000) { webViews().also { before = it }.isNotEmpty() }
            endRenderer()
            rule.waitUntil(10_000) { webViews().none { it in before } }
        }
        rule.onNodeWithTag(ReaderTags.ERROR).assertIsDisplayed()
        rule.onNodeWithText(text(R.string.reader_error_crashed)).assertIsDisplayed()
    }

    @Test fun `the settings of a pdf are only the ones that apply`() {
        show(ReaderBook(epub, BookFormat.Pdf, "A PDF")) // the file is no PDF: the sheet is what is tested
        rule.waitUntil(10_000) { rule.onAllNodesWithTagSafe(ReaderTags.SETTINGS) }
        rule.onNodeWithTag(ReaderTags.SETTINGS).performClick()
        rule.onNodeWithText(text(R.string.reader_pdf_note)).assertIsDisplayed()
        rule.onNodeWithTag(ReaderSettingsTags.flow(ReadingFlow.Scrolled)).assertIsDisplayed()
        assertTrue(!rule.onAllNodesWithTagSafe(ReaderSettingsTags.FONT_LARGER))
        assertTrue(!rule.onAllNodesWithTagSafe(ReaderSettingsTags.theme(ReaderTheme.Sepia)))
    }

    @Test fun `the screen flushes the position when it leaves`() {
        show(ReaderBook(epub, BookFormat.Epub, "Mini Book"))
        rule.waitUntil(10_000) { rule.onAllNodesWithTagSafe(ReaderTags.TOP_BAR) }
        rule.activityRule.scenario.moveToState(androidx.lifecycle.Lifecycle.State.CREATED)
        assertTrue("flushes: $flushes", flushes >= 1)
    }
}

private fun androidx.compose.ui.test.junit4.AndroidComposeTestRule<*, *>.onAllNodesWithTagSafe(tag: String) =
    onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty()

private fun androidx.compose.ui.test.junit4.AndroidComposeTestRule<*, *>.onAllNodesWithTextSafe(text: String) =
    onAllNodesWithText(text).fetchSemanticsNodes().isNotEmpty()
