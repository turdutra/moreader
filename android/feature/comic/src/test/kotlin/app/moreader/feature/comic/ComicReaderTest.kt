package app.moreader.feature.comic

import android.content.Context
import android.provider.Settings
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.remember
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsNotDisplayed
import androidx.compose.ui.test.click
import androidx.compose.ui.test.doubleClick
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performKeyInput
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeLeft
import androidx.compose.ui.test.swipeRight
import androidx.compose.ui.test.swipeUp
import androidx.test.core.app.ApplicationProvider
import coil3.ColorImage
import coil3.ImageLoader
import coil3.decode.DataSource
import coil3.intercept.Interceptor
import coil3.request.SuccessResult
import coil3.test.FakeImageLoaderEngine
import java.util.concurrent.CopyOnWriteArrayList
import kotlinx.coroutines.CompletableDeferred
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

private const val PAGES = 6

/** A comic of [count] pages whose "URLs" say which page and width were asked for. */
private class FakeSource(
    private val count: Int = PAGES,
    private val dims: (Int) -> Pair<Int, Int>? = { 600 to 900 },
    private var failures: Int = 0,
) : PageSource {
    override suspend fun pages(): List<PageInfo> {
        if (failures > 0) {
            failures -= 1
            error("offline")
        }
        return List(count) { PageInfo(it, "page-$it.jpg", dims(it)?.first, dims(it)?.second) }
    }

    override fun imageRequest(index: Int, maxWidthPx: Int): Any = "page/$index?w=$maxWidthPx"
}

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36])
class ComicReaderTest {
    @get:Rule
    val rule = createComposeRule()

    private val context: Context = ApplicationProvider.getApplicationContext()
    private val requested = CopyOnWriteArrayList<String>()
    private val decoders = CopyOnWriteArrayList<Pair<String, Boolean>>()
    private val changes = CopyOnWriteArrayList<Pair<Int, Int>>()
    private val settingsChanges = CopyOnWriteArrayList<ComicSettings>()
    private var exits = 0
    private var nexts = 0
    private val toggled = CopyOnWriteArrayList<Pair<Int, Int>>()
    private val bookmarkPages = mutableStateOf<List<Int>?>(null)

    private val imageLoader: ImageLoader =
        ImageLoader.Builder(context)
            .components {
                add(
                    Interceptor { chain ->
                        requested.add(chain.request.data.toString())
                        decoders.add(chain.request.data.toString() to (chain.request.decoderFactory != null))
                        chain.proceed()
                    },
                )
                add(FakeImageLoaderEngine.Builder().default(ColorImage(0xFF336699.toInt())).build())
            }
            .build()

    private fun show(
        source: PageSource = FakeSource(),
        settings: ComicSettings = ComicSettings(),
        start: Int = 1,
        nextLabel: String? = null,
        withNext: Boolean = false,
    ) {
        rule.setContent {
            var current by remember { mutableStateOf(settings) }
            ComicReader(
                source = source,
                settings = current,
                startPage = start,
                onPageChanged = { page, pages -> changes.add(page to pages) },
                onSettingsChanged = {
                    settingsChanges.add(it)
                    current = it
                },
                onExit = { exits += 1 },
                nextLabel = nextLabel,
                onNext = if (withNext) ({ nexts += 1 }) else null,
                imageLoader = imageLoader,
                title = "Vol. 2",
                bookmarks =
                    bookmarkPages.value?.let { pages ->
                        ComicBookmarks(pages) { page, count ->
                            toggled.add(page to count)
                            bookmarkPages.value = if (page in pages) pages - page else (pages + page).sorted()
                        }
                    },
            )
        }
        rule.waitForIdle()
    }

    @Test fun `a page of an impossible shape is shown like any other, not the end of the app`() {
        val thin = PageInfo(index = 0, name = "thin.png", width = 1, height = 60_000)
        val wide = PageInfo(index = 1, name = "wide.png", width = 60_000, height = 1)
        val huge = PageInfo(index = 2, name = "huge.png", width = 60_000, height = 60_000)
        val source =
            object : PageSource {
                override suspend fun pages() = listOf(thin, wide, huge)

                override fun imageRequest(index: Int, maxWidthPx: Int): Any = "page/$index?w=$maxWidthPx"
            }
        var settings by mutableStateOf(ComicSettings())
        var start by mutableStateOf(1)
        rule.setContent {
            androidx.compose.runtime.key(start, settings) {
                ComicReader(source, settings, start, { _, _ -> }, {}, {}, null, null, imageLoader)
            }
        }
        for (shown in listOf(PageFit.WIDTH, PageFit.HEIGHT, PageFit.ORIGINAL, PageFit.SCREEN).map { ComicSettings(fit = it) } +
            ComicSettings(direction = ReadingDirection.WEBTOON)) {
            for (page in 1..3) {
                settings = shown
                start = page
                rule.waitForIdle()
                assertShowing("Page $page of 3")
            }
        }
    }

    private fun settle() {
        rule.mainClock.advanceTimeBy(1_500)
        rule.waitForIdle()
    }

    private fun assertShowing(description: String) {
        rule.onNodeWithTag(TAG_BODY).assert(
            SemanticsMatcher.expectValue(SemanticsProperties.StateDescription, description),
        )
    }

    private fun invokeAction(label: String) {
        val node = rule.onNodeWithTag(TAG_BODY).fetchSemanticsNode()
        val action = node.config[SemanticsActions.CustomActions].first { it.label == label }
        rule.runOnIdle { action.action() }
        settle()
    }

    private fun next() = invokeAction("Next page")

    private fun previous() = invokeAction("Previous page")

    /** A tap in the middle hides the bars, so a swipe from the bottom edge reaches the pages. */
    private fun hideBarsOfWebtoon() {
        rule.onNodeWithTag(TAG_WEBTOON).performTouchInput { click(center) }
        settle()
        rule.onNodeWithTag(TAG_BOTTOM_BAR).assertDoesNotExist()
    }

    private fun tapPager(fraction: Float) {
        rule.onNodeWithTag(TAG_PAGER).performTouchInput { click(Offset(width * fraction, height * 0.4f)) }
        settle()
    }

    // --- opening ---------------------------------------------------------------------------------

    @Test
    fun opensOnTheStartPageAndDoesNotReportIt() {
        show(start = 3)
        assertShowing("Page 3 of 6")
        rule.onNodeWithText("3 / 6").assertIsDisplayed()
        assertTrue(changes.isEmpty())
    }

    @Test
    fun theStartPageIsClamped() {
        show(start = 99)
        assertShowing("Page 6 of 6")
    }

    @Test
    fun theTopBarShowsTheTitleAndBackExits() {
        show()
        rule.onNodeWithText("Vol. 2").assertIsDisplayed()
        rule.onNodeWithContentDescription("Back").performClick()
        assertEquals(1, exits)
    }

    @Test
    fun anUnreachableServerOffersARetry() {
        show(source = FakeSource(failures = 1))
        rule.onNodeWithText("Could not load the pages.").assertIsDisplayed()
        rule.onNodeWithText("Retry").performClick()
        settle()
        assertShowing("Page 1 of 6")
    }

    @Test
    fun anEmptyComicSaysSo() {
        show(source = FakeSource(count = 0))
        rule.onNodeWithText("This comic has no pages.").assertIsDisplayed()
    }

    // --- wide pages in halves --------------------------------------------------------------------

    /** Page 2 is wide. */
    private fun withSpread() = FakeSource(count = 4, dims = { if (it == 1) 1400 to 900 else 600 to 900 })

    @Test
    fun aWidePageIsReadInTwoHalvesAndCountsAsOne() {
        show(source = withSpread(), settings = ComicSettings(splitWide = true))
        next()
        assertShowing("Page 2 of 4")
        next()
        assertShowing("Page 2 of 4")
        next()
        assertShowing("Page 3 of 4")
        assertEquals(listOf(2 to 4, 3 to 4), changes.toList())
        // Back from page 3: the second half of page 2, then its first, then page 1.
        previous()
        previous()
        assertShowing("Page 2 of 4")
        previous()
        assertShowing("Page 1 of 4")
    }

    @Test
    fun splittingIsOffByDefault() {
        show(source = withSpread())
        next()
        next()
        assertShowing("Page 3 of 4")
    }

    @Test
    fun useForAllComicsHandsOverTheSettings() {
        var used: ComicSettings? = null
        rule.setContent {
            SettingsPanel(ComicSettings(grey = true), ReaderTheme.NIGHT.palette(), {}, {}, onUseForAll = { used = ComicSettings(grey = true) })
        }
        rule.onNodeWithText("Use for all comics").performScrollTo().performClick()
        assertEquals(ComicSettings(grey = true), used)
        rule.onNodeWithText("Now the default for comics").assertIsDisplayed()
    }

    @Test
    fun aPageOfUnknownShapeIsPreloadedAsItWillBeShown() {
        // Else a scaled-down copy would sit in the memory cache under the sharp one's name.
        show(source = FakeSource(dims = { null }))
        settle()
        val pages = decoders.filterNot { it.first.endsWith("?w=$THUMBNAIL_MAX_WIDTH_PX") }
        assertTrue(pages.any { it.first.startsWith("page/3?") })
        assertTrue("$pages", pages.all { it.second })
    }

    // --- what is loaded first --------------------------------------------------------------------

    /** Images that arrive when the test says so. */
    private class HeldImages(context: Context) {
        val asked = CopyOnWriteArrayList<String>()
        private val held = java.util.concurrent.ConcurrentHashMap<String, CompletableDeferred<Unit>>()

        val loader: ImageLoader =
            ImageLoader.Builder(context)
                .components {
                    add(
                        Interceptor { chain ->
                            val what = chain.request.data.toString()
                            asked.add(what)
                            held.getOrPut(what) { CompletableDeferred() }.await()
                            SuccessResult(ColorImage(0xFF336699.toInt()), chain.request, DataSource.NETWORK)
                        },
                    )
                }
                .build()

        fun arrive(what: String) {
            held.getOrPut(what) { CompletableDeferred() }.complete(Unit)
        }
    }

    private fun showHeld(images: HeldImages, start: Int) {
        rule.setContent {
            ComicReader(FakeSource(), ComicSettings(), start, { _, _ -> }, {}, {}, null, null, images.loader)
        }
        rule.waitForIdle()
    }

    private val HeldImages.pages get() = asked.filter { "w=200" !in it }.map { it.substringAfter("page/").substringBefore("?").toInt() }
    private val HeldImages.thumbnails get() = asked.filter { "w=200" in it }

    private fun HeldImages.arrivePage(page: Int) {
        arrive(asked.first { it.startsWith("page/$page?") && "w=200" !in it })
        settle()
    }

    @Test
    fun thePageOnScreenIsLoadedBeforeTheOnesAroundItAndTheThumbnailsLast() {
        val images = HeldImages(context)
        showHeld(images, start = 3)
        settle()
        assertEquals("only the page that is looked at", setOf(2), images.pages.toSet())
        assertEquals("no thumbnail yet", emptyList<String>(), images.thumbnails)

        images.arrivePage(2)
        rule.waitUntil(5_000) { images.pages.toSet() == setOf(1, 2, 3, 4, 5) }
        assertEquals("the next page first", emptyList<String>(), images.thumbnails)

        images.arrivePage(3)
        rule.waitUntil(5_000) { images.thumbnails.isNotEmpty() }
    }

    @Test
    fun aPageThatCannotBeHadDoesNotHoldBackTheOthers() {
        val failing =
            ImageLoader.Builder(context)
                .components {
                    add(
                        Interceptor { chain ->
                            requested.add(chain.request.data.toString())
                            if ("page/2?" in chain.request.data.toString()) error("the server cannot read it")
                            chain.proceed()
                        },
                    )
                    add(FakeImageLoaderEngine.Builder().default(ColorImage(0xFF336699.toInt())).build())
                }
                .build()
        rule.setContent { ComicReader(FakeSource(), ComicSettings(), 3, { _, _ -> }, {}, {}, null, null, failing) }
        rule.waitForIdle()
        settle()
        assertTrue(requested.any { it.startsWith("page/3?") })
        assertTrue(requested.any { "w=200" in it })
    }

    @Test
    fun whatIsFetchedAheadIsWhatTheReaderAsksFor() {
        val looks =
            listOf(
                ComicSettings(),
                ComicSettings(fit = PageFit.HEIGHT),
                ComicSettings(fit = PageFit.ORIGINAL),
                ComicSettings(layout = PageLayout.DOUBLE),
                ComicSettings(layout = PageLayout.DOUBLE, coverAlone = false),
                ComicSettings(direction = ReadingDirection.WEBTOON),
            )
        var look by mutableStateOf(-1)
        val source = FakeSource(dims = { null })
        lateinit var window: ComicWindow
        rule.setContent {
            val size = LocalWindowInfo.current.containerSize
            val density = LocalDensity.current.density
            window = ComicWindow(size.width / density, size.height / density, density)
            key(look) {
                looks.getOrNull(look)?.let { ComicReader(source, it, 4, { _, _ -> }, {}, {}, null, null, imageLoader) }
            }
        }
        rule.waitForIdle()
        for (at in looks.indices) {
            requested.clear()
            look = at
            settle()
            val ahead = firstImages(source, looks[at], PAGES, 4, window, 3)
            assertTrue("${looks[at]}: $ahead of $requested", requested.containsAll(ahead))
        }
        assertEquals("not beyond the last page", 1, firstImages(source, ComicSettings(), PAGES, PAGES, window, 3).size)
    }

    /** Pages known by their number at first, then as the server lists them. */
    private class CountedSource(counted: Int, private val real: Int) : PageSource {
        val confirmed = CompletableDeferred<Unit>()
        private val first = List(counted) { PageInfo(it, "") }

        override suspend fun pages() = first

        override suspend fun confirmed(): List<PageInfo> {
            confirmed.await()
            return List(real) { PageInfo(it, "page-$it.jpg") }
        }

        override fun imageRequest(index: Int, maxWidthPx: Int): Any = "page/$index?w=$maxWidthPx"
    }

    @Test
    fun theRealPageListReplacesTheCountedOneWhereTheReaderIs() {
        val source = CountedSource(counted = 4, real = 6)
        show(source = source, start = 3)
        assertShowing("Page 3 of 4")
        tapPager(0.9f)
        assertShowing("Page 4 of 4")
        source.confirmed.complete(Unit)
        settle()
        assertShowing("Page 4 of 6")
        tapPager(0.9f)
        assertShowing("Page 5 of 6")
        assertEquals(listOf(4 to 4, 5 to 6), changes.toList())
    }

    @Test
    fun aListThatSaysNothingNewChangesNothing() {
        val source = CountedSource(counted = 6, real = 6)
        show(source = source, start = 3)
        val before = requested.size
        source.confirmed.complete(Unit)
        settle()
        assertShowing("Page 3 of 6")
        assertEquals("nothing is loaded again", before, requested.size)
        assertTrue(changes.isEmpty())
    }

    // --- hidden pages (ADR 0039 slice 13) --------------------------------------------------------

    /** Six pages of which the third and the last are hidden. */
    private fun withHidden() =
        object : PageSource {
            override suspend fun pages() =
                List(PAGES) { PageInfo(it, "page-$it.jpg", 600, 900, hidden = it == 2 || it == 5) }

            override fun imageRequest(index: Int, maxWidthPx: Int): Any = "page/$index?w=$maxWidthPx"
        }

    @Test
    fun hiddenPagesAreSkippedAndTheOthersKeepTheirNumbers() {
        show(source = withHidden(), start = 2)
        assertShowing("Page 2 of 5")
        next()
        assertShowing("Page 4 of 5")
        next()
        assertShowing("Page 5 of 5")
        assertEquals(listOf(4 to 6, 5 to 6), changes.toList())
        assertTrue(requested.none { it.startsWith("page/2?") || it.startsWith("page/5?") })
    }

    @Test
    fun aPlaceThatIsHiddenNowOpensAtTheNextPage() {
        show(source = withHidden(), start = 3)
        assertShowing("Page 4 of 5")
    }

    @Test
    fun aBookmarkOnAHiddenPageOpensIt() {
        bookmarkPages.value = listOf(3)
        show(source = withHidden())
        rule.onNodeWithTag(TAG_BOOKMARK_LIST).performClick()
        rule.onNodeWithText("Page 3").performClick()
        settle()
        assertShowing("Page 3 of 5")
        rule.onNodeWithText("Hidden page").assertIsDisplayed()
        next()
        assertShowing("Page 4 of 5")
    }

    @Test
    fun theSwitchShowsTheHiddenPagesAgain() {
        show(source = withHidden(), settings = ComicSettings(showHidden = true), start = 3)
        assertShowing("Page 3 of 6")
        rule.onNodeWithText("Hidden page").assertIsDisplayed()
    }

    // --- tap zones and swipes --------------------------------------------------------------------

    @Test
    fun leftToRightTapZones() {
        show(start = 3)
        tapPager(0.9f)
        assertShowing("Page 4 of 6")
        tapPager(0.1f)
        assertShowing("Page 3 of 6")
        assertEquals(listOf(4 to 6, 3 to 6), changes.toList())
    }

    @Test
    fun rightToLeftTapZonesAreFlipped() {
        show(start = 3, settings = ComicSettings(direction = ReadingDirection.RTL))
        tapPager(0.1f)
        assertShowing("Page 4 of 6")
        tapPager(0.9f)
        assertShowing("Page 3 of 6")
    }

    @Test
    fun theMiddleThirdTogglesTheBars() {
        show()
        rule.onNodeWithTag(TAG_BOTTOM_BAR).assertIsDisplayed()
        tapPager(0.5f)
        rule.onNodeWithTag(TAG_BOTTOM_BAR).assertDoesNotExist()
        rule.onNodeWithTag(TAG_TOP_BAR).assertDoesNotExist()
        assertShowing("Page 1 of 6")
        tapPager(0.5f)
        rule.onNodeWithTag(TAG_BOTTOM_BAR).assertIsDisplayed()
    }

    @Test
    fun swipingLeftGoesForwardLeftToRight() {
        show()
        rule.onNodeWithTag(TAG_PAGER).performTouchInput { swipeLeft() }
        settle()
        assertShowing("Page 2 of 6")
    }

    @Test
    fun swipingRightGoesForwardRightToLeft() {
        show(settings = ComicSettings(direction = ReadingDirection.RTL))
        rule.onNodeWithTag(TAG_PAGER).performTouchInput { swipeRight() }
        settle()
        assertShowing("Page 2 of 6")
        rule.onNodeWithTag(TAG_PAGER).performTouchInput { swipeLeft() }
        settle()
        assertShowing("Page 1 of 6")
    }

    @Test
    fun aZoomedPageDoesNotSwipe() {
        show()
        rule.onNodeWithTag(TAG_PAGER).performTouchInput { doubleClick(center) }
        settle()
        rule.onNodeWithTag(TAG_PAGER).performTouchInput { swipeLeft() }
        settle()
        assertShowing("Page 1 of 6")
        // a second double tap zooms back out, and swiping works again
        rule.onNodeWithTag(TAG_PAGER).performTouchInput { doubleClick(center) }
        settle()
        rule.onNodeWithTag(TAG_PAGER).performTouchInput { swipeLeft() }
        settle()
        assertShowing("Page 2 of 6")
    }

    // --- spreads ---------------------------------------------------------------------------------

    @Test
    fun doublePageModeShowsTheCoverAloneThenSpreads() {
        show(settings = ComicSettings(layout = PageLayout.DOUBLE))
        assertShowing("Page 1 of 6")
        rule.onNodeWithContentDescription("Page 2 of 6").assertIsNotDisplayed() // composed, off screen
        next()
        assertShowing("Pages 2 and 3 of 6")
        rule.onNodeWithContentDescription("Page 2 of 6").assertIsDisplayed()
        rule.onNodeWithContentDescription("Page 3 of 6").assertIsDisplayed()
        val left = rule.onNodeWithContentDescription("Page 2 of 6").fetchSemanticsNode().boundsInRoot.left
        val right = rule.onNodeWithContentDescription("Page 3 of 6").fetchSemanticsNode().boundsInRoot.left
        assertTrue("page 2 is left of page 3", left < right)
        // the position reported is the last page of the spread
        assertEquals(listOf(3 to 6), changes.toList())
    }

    @Test
    fun rightToLeftSpreadsPutTheFirstPageOnTheRight() {
        show(settings = ComicSettings(layout = PageLayout.DOUBLE, direction = ReadingDirection.RTL))
        next()
        assertShowing("Pages 2 and 3 of 6")
        val left = rule.onNodeWithContentDescription("Page 2 of 6").fetchSemanticsNode().boundsInRoot.left
        val right = rule.onNodeWithContentDescription("Page 3 of 6").fetchSemanticsNode().boundsInRoot.left
        assertTrue("page 2 is right of page 3", left > right)
    }

    @Test
    fun aWidePageStandsAloneInDoubleMode() {
        // page 3 (index 2) is a landscape double-page drawing
        val source = FakeSource(dims = { if (it == 2) 1600 to 900 else 600 to 900 })
        show(source = source, settings = ComicSettings(layout = PageLayout.DOUBLE), start = 2)
        assertShowing("Page 2 of 6")
        next()
        assertShowing("Page 3 of 6")
        next()
        assertShowing("Pages 4 and 5 of 6")
    }

    @Test
    @Config(sdk = [36], qualifiers = "w1000dp-h600dp-land-mdpi")
    fun autoLayoutPairsPagesOnAWideLandscapeWindow() {
        show(settings = ComicSettings(layout = PageLayout.AUTO))
        next()
        assertShowing("Pages 2 and 3 of 6")
    }

    @Test
    fun autoLayoutShowsOnePageOnAPhone() {
        show(settings = ComicSettings(layout = PageLayout.AUTO))
        next()
        assertShowing("Page 2 of 6")
    }

    // --- webtoon ---------------------------------------------------------------------------------

    @Test
    fun webtoonModeScrollsAndReportsTheVisiblePage() {
        show(settings = ComicSettings(direction = ReadingDirection.WEBTOON))
        rule.onNodeWithTag(TAG_WEBTOON).assertIsDisplayed()
        rule.onAllNodesWithTag(TAG_PAGER).assertCountEquals(0)
        assertShowing("Page 1 of 6")
        assertTrue(changes.isEmpty())
        hideBarsOfWebtoon()
        repeat(10) {
            rule.onNodeWithTag(TAG_WEBTOON).performTouchInput { swipeUp() }
            settle()
        }
        assertShowing("Page 6 of 6")
        assertEquals(6 to 6, changes.last())
        assertTrue(changes.map { it.first }.zipWithNext().all { (a, b) -> b > a })
    }

    @Test
    fun webtoonOpensOnTheStartPageWithoutReporting() {
        show(settings = ComicSettings(direction = ReadingDirection.WEBTOON), start = 4)
        assertShowing("Page 4 of 6")
        assertTrue(changes.isEmpty())
    }

    @Test
    fun webtoonNextAndPreviousScrollAScreen() {
        show(settings = ComicSettings(direction = ReadingDirection.WEBTOON))
        next()
        next()
        assertTrue("moved on", changes.isNotEmpty() && changes.last().first >= 2)
        previous()
        previous()
        assertShowing("Page 1 of 6")
    }

    // --- the next card -----------------------------------------------------------------------------

    @Test
    fun aNextCardFollowsTheLastPage() {
        show(nextLabel = "Vol. 3", withNext = true)
        repeat(PAGES - 1) { next() }
        assertShowing("Page 6 of 6")
        rule.onNodeWithTag(TAG_END_CARD).assertIsNotDisplayed() // composed next to the last page, off screen
        next()
        rule.onNodeWithTag(TAG_END_CARD).assertIsDisplayed()
        rule.onNodeWithText("Next: Vol. 3").assertIsDisplayed()
        rule.onNodeWithText("Next: Vol. 3").performClick()
        assertEquals(1, nexts)
        // the position stays the last page
        assertEquals(6 to 6, changes.last())
        previous()
        assertShowing("Page 6 of 6")
    }

    @Test
    fun withoutANextVolumeThereIsNoCard() {
        show()
        repeat(PAGES + 2) { next() }
        assertShowing("Page 6 of 6")
        rule.onAllNodesWithTag(TAG_END_CARD).assertCountEquals(0)
    }

    @Test
    fun aLabelWithoutAnActionShowsNoCard() {
        show(nextLabel = "Vol. 3", withNext = false)
        repeat(PAGES + 1) { next() }
        rule.onAllNodesWithTag(TAG_END_CARD).assertCountEquals(0)
    }

    @Test
    fun theNextCardEndsAWebtoonToo() {
        show(
            settings = ComicSettings(direction = ReadingDirection.WEBTOON),
            nextLabel = "Vol. 3",
            withNext = true,
        )
        hideBarsOfWebtoon()
        repeat(12) {
            rule.onNodeWithTag(TAG_WEBTOON).performTouchInput { swipeUp() }
            settle()
        }
        rule.onNodeWithText("Next: Vol. 3").assertIsDisplayed()
        assertShowing("Page 6 of 6")
    }

    // --- reporting, settings, accessibility ------------------------------------------------------------

    @Test
    fun everyMoveIsReportedWithThePageCount() {
        show()
        next()
        next()
        previous()
        assertEquals(listOf(2 to 6, 3 to 6, 2 to 6), changes.toList())
    }

    @Test
    fun theSettingsPanelChangesTheDirection() {
        show()
        rule.onAllNodesWithTag(TAG_SETTINGS).assertCountEquals(0)
        rule.onNodeWithContentDescription("Reader settings").performClick()
        rule.onNodeWithTag(TAG_SETTINGS).assertIsDisplayed()
        rule.onNodeWithText("Right to left").performClick()
        rule.waitForIdle()
        assertEquals(ReadingDirection.RTL, settingsChanges.last().direction)
        // the app passes it back: the reader now reads right to left
        rule.onNodeWithContentDescription("Close").performClick()
        rule.onAllNodesWithTag(TAG_SETTINGS).assertCountEquals(0)
        tapPager(0.1f)
        assertShowing("Page 2 of 6")
    }

    @Test
    fun theThemeSetsTheBackground() {
        show(settings = ComicSettings(theme = ReaderTheme.SEPIA))
        rule.onNodeWithTag(TAG_READER).assertIsDisplayed()
        assertEquals(androidx.compose.ui.graphics.Color(0xFFF4ECD8), ReaderTheme.SEPIA.palette().background)
    }

    @Test
    fun thePagesAreDescribedForTalkBack() {
        show()
        rule.onNodeWithContentDescription("Page 1 of 6").assertIsDisplayed()
        val actions =
            rule.onNodeWithTag(TAG_BODY).fetchSemanticsNode().config[SemanticsActions.CustomActions].map { it.label }
        assertEquals(listOf("Next page", "Previous page"), actions)
        rule.onNodeWithContentDescription("Go to page 4").performClick()
        settle()
        assertShowing("Page 4 of 6")
    }

    @Test
    fun theThumbnailsAreRequestedAtMaxWidth200() {
        show()
        rule.waitUntil(5_000) { requested.any { it == "page/0?w=200" } }
    }

    @Test
    fun theNextThreePagesAndThePreviousOneArePreloadedAtTheScreenWidth() {
        show(start = 3)
        // Robolectric's window is 320 dp at 1x: a page fitted to the screen is 320 px wide
        val wanted = listOf(3, 4, 5, 1).map { "page/$it?w=320" }
        rule.waitUntil(5_000) { requested.containsAll(wanted) }
        assertTrue(requested.contains("page/2?w=320"))
        assertFalse("not the page after the window", requested.contains("page/0?w=320"))
    }

    @Test
    fun noAnimationsMeansPagesJumpWithoutSliding() {
        Settings.Global.putFloat(context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 0f)
        try {
            show()
            rule.mainClock.autoAdvance = false
            val node = rule.onNodeWithTag(TAG_BODY).fetchSemanticsNode()
            val action = node.config[SemanticsActions.CustomActions].first { it.label == "Next page" }
            rule.runOnIdle { action.action() }
            rule.mainClock.advanceTimeByFrame()
            rule.mainClock.advanceTimeByFrame()
            assertShowing("Page 2 of 6")
        } finally {
            rule.mainClock.autoAdvance = true
            Settings.Global.putFloat(context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f)
        }
    }

    @Test
    fun withoutBookmarksTheBarHasNoBookmarkButtons() {
        show()
        rule.onNodeWithTag(TAG_BOOKMARK_TOGGLE).assertDoesNotExist()
        rule.onNodeWithTag(TAG_BOOKMARK_LIST).assertDoesNotExist()
    }

    @Test
    fun theStarMarksTheCurrentPageAndTheListGoesThere() {
        bookmarkPages.value = listOf(5)
        show()
        // page 1: not marked; the star asks the app to add it, with the page count
        rule.onNodeWithContentDescription("Bookmark this page").performClick()
        rule.waitForIdle()
        assertEquals(listOf(1 to PAGES), toggled.toList())
        // now it is marked: the star offers to remove it
        rule.onNodeWithContentDescription("Remove the bookmark from this page").assertIsDisplayed()

        rule.onNodeWithTag(TAG_BOOKMARK_LIST).performClick()
        rule.waitForIdle()
        rule.onNodeWithTag(TAG_BOOKMARKS).assertIsDisplayed()
        rule.onNodeWithText("Page 5").assertIsDisplayed()
        rule.onNodeWithText("Page 5").performClick()
        settle()
        assertShowing("Page 5 of 6")
        rule.onNodeWithTag(TAG_BOOKMARKS).assertDoesNotExist()
    }

    @Test
    fun aBookmarkCanBeRemovedFromTheList() {
        bookmarkPages.value = listOf(2, 4)
        show()
        rule.onNodeWithTag(TAG_BOOKMARK_LIST).performClick()
        rule.waitForIdle()
        rule.onNodeWithContentDescription("Remove the bookmark on page 4").performClick()
        rule.waitForIdle()
        assertEquals(listOf(4 to PAGES), toggled.toList())
        rule.onNodeWithText("Page 4").assertDoesNotExist()
        rule.onNodeWithText("Page 2").assertIsDisplayed()
    }

    @Test
    fun keysTurnThePagesWhenAsked() {
        show(settings = ComicSettings(volumeKeys = true))
        rule.onNodeWithTag(TAG_BODY).performKeyPress(android.view.KeyEvent.KEYCODE_VOLUME_DOWN)
        settle()
        assertShowing("Page 2 of 6")
        rule.onNodeWithTag(TAG_BODY).performKeyPress(android.view.KeyEvent.KEYCODE_VOLUME_UP)
        settle()
        assertShowing("Page 1 of 6")
    }
}

private fun androidx.compose.ui.test.SemanticsNodeInteraction.performKeyPress(keyCode: Int) {
    performKeyInput {
        keyDown(androidx.compose.ui.input.key.Key(keyCode))
        keyUp(androidx.compose.ui.input.key.Key(keyCode))
    }
}
