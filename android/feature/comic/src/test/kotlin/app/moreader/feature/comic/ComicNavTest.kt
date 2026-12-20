package app.moreader.feature.comic

import android.view.KeyEvent
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ComicNavTest {
    // --- spreads -----------------------------------------------------------------------------

    @Test
    fun singleModeShowsEveryPageAlone() {
        assertEquals(listOf(listOf(0), listOf(1), listOf(2)), buildSpreads(3, double = false))
    }

    @Test
    fun doubleModeKeepsTheCoverAloneThenPairs() {
        assertEquals(
            listOf(listOf(0), listOf(1, 2), listOf(3, 4), listOf(5)),
            buildSpreads(6, double = true),
        )
    }

    @Test
    fun doubleModeCanPairFromThePageOneWhenTheCoverIsNotAlone() {
        assertEquals(
            listOf(listOf(0, 1), listOf(2, 3), listOf(4)),
            buildSpreads(5, double = true, coverAlone = false),
        )
    }

    @Test
    fun aWidePageStandsAloneAndPairingStartsAgainAfterIt() {
        // pages 0 (cover), 3 and 4 are landscape
        val wide = setOf(3)
        assertEquals(
            listOf(listOf(0), listOf(1, 2), listOf(3), listOf(4, 5), listOf(6)),
            buildSpreads(7, double = true) { it in wide },
        )
    }

    @Test
    fun aPageBeforeAWidePageIsNotPairedWithIt() {
        // 1 would pair with 2, but 2 is wide: 1 stands alone
        assertEquals(
            listOf(listOf(0), listOf(1), listOf(2), listOf(3, 4)),
            buildSpreads(5, double = true) { it == 2 },
        )
    }

    @Test
    fun aWideCoverStandsAloneAnyway() {
        assertEquals(listOf(listOf(0), listOf(1, 2)), buildSpreads(3, double = true) { it == 0 })
    }

    @Test
    fun noPagesNoSpreads() {
        assertEquals(emptyList<List<Int>>(), buildSpreads(0, double = true))
    }

    @Test
    fun spreadIndexFindsThePageAndClamps() {
        val spreads = buildSpreads(6, double = true)
        assertEquals(0, spreadIndexOf(spreads, 0))
        assertEquals(1, spreadIndexOf(spreads, 1))
        assertEquals(1, spreadIndexOf(spreads, 2))
        assertEquals(3, spreadIndexOf(spreads, 5))
        assertEquals(3, spreadIndexOf(spreads, 99))
        assertEquals(0, spreadIndexOf(spreads, -4))
        assertEquals(0, spreadIndexOf(emptyList(), 3))
    }

    @Test
    fun rightToLeftPutsTheFirstPageOnTheRight() {
        assertEquals(listOf(1, 2), screenOrder(listOf(1, 2), rtl = false))
        assertEquals(listOf(2, 1), screenOrder(listOf(1, 2), rtl = true))
        assertEquals(listOf(0), screenOrder(listOf(0), rtl = true))
    }

    @Test
    fun stepsStopAtBothEnds() {
        assertEquals(Step(1, null), stepSpread(0, 3, forward = true))
        assertEquals(Step(2, Step.Edge.END), stepSpread(2, 3, forward = true))
        assertEquals(Step(1, null), stepSpread(2, 3, forward = false))
        assertEquals(Step(0, Step.Edge.START), stepSpread(0, 3, forward = false))
        assertEquals(Step(0, null), stepSpread(0, 0, forward = true))
        assertEquals(Step(2, Step.Edge.END), stepSpread(9, 3, forward = true))
    }

    // --- modes ---------------------------------------------------------------------------------

    @Test
    fun webtoonDirectionAlwaysScrolls() {
        val s = ComicSettings(direction = ReadingDirection.WEBTOON, layout = PageLayout.DOUBLE)
        assertEquals(ReaderMode.WEBTOON, effectiveMode(s, 1200f, 800f))
    }

    @Test
    fun autoLayoutPicksDoubleOnlyOnAWideLandscapeWindow() {
        val auto = ComicSettings(layout = PageLayout.AUTO)
        assertEquals(ReaderMode.DOUBLE, effectiveMode(auto, 1280f, 800f))
        assertEquals(ReaderMode.SINGLE, effectiveMode(auto, 800f, 1280f)) // portrait tablet
        assertEquals(ReaderMode.SINGLE, effectiveMode(auto, 411f, 800f)) // phone
        assertEquals(ReaderMode.SINGLE, effectiveMode(auto, 860f, 500f)) // narrow landscape
    }

    @Test
    fun explicitLayoutsIgnoreTheWindow() {
        assertEquals(ReaderMode.SINGLE, effectiveMode(ComicSettings(layout = PageLayout.SINGLE), 1600f, 900f))
        assertEquals(ReaderMode.DOUBLE, effectiveMode(ComicSettings(layout = PageLayout.DOUBLE), 400f, 800f))
    }

    // --- taps and keys -------------------------------------------------------------------------

    @Test
    fun tapZonesAreThirdsAndFlipInRightToLeft() {
        assertEquals(TapAction.PREVIOUS, tapAction(10f, 300f, rtl = false))
        assertEquals(TapAction.TOGGLE_CHROME, tapAction(150f, 300f, rtl = false))
        assertEquals(TapAction.NEXT, tapAction(290f, 300f, rtl = false))
        assertEquals(TapAction.NEXT, tapAction(10f, 300f, rtl = true))
        assertEquals(TapAction.TOGGLE_CHROME, tapAction(150f, 300f, rtl = true))
        assertEquals(TapAction.PREVIOUS, tapAction(290f, 300f, rtl = true))
    }

    @Test
    fun tapZoneBoundariesBelongToTheMiddle() {
        assertEquals(TapAction.TOGGLE_CHROME, tapAction(100f, 300f, rtl = false))
        assertEquals(TapAction.TOGGLE_CHROME, tapAction(200f, 300f, rtl = false))
        assertEquals(TapAction.PREVIOUS, tapAction(99f, 300f, rtl = false))
        assertEquals(TapAction.NEXT, tapAction(201f, 300f, rtl = false))
        assertEquals(TapAction.TOGGLE_CHROME, tapAction(5f, 0f, rtl = false))
    }

    private fun key(code: Int, rtl: Boolean = false, webtoon: Boolean = false, shift: Boolean = false, volume: Boolean = false) =
        keyCommand(code, shift, rtl, webtoon, volume)

    @Test
    fun arrowKeysFollowTheReadingDirection() {
        assertEquals(ReaderCommand.NEXT, key(KeyEvent.KEYCODE_DPAD_RIGHT))
        assertEquals(ReaderCommand.PREVIOUS, key(KeyEvent.KEYCODE_DPAD_LEFT))
        assertEquals(ReaderCommand.PREVIOUS, key(KeyEvent.KEYCODE_DPAD_RIGHT, rtl = true))
        assertEquals(ReaderCommand.NEXT, key(KeyEvent.KEYCODE_DPAD_LEFT, rtl = true))
    }

    @Test
    fun pageKeysAndSpaceAlwaysMeanForwardAndBack() {
        for (rtl in listOf(false, true)) {
            assertEquals(ReaderCommand.NEXT, key(KeyEvent.KEYCODE_PAGE_DOWN, rtl))
            assertEquals(ReaderCommand.PREVIOUS, key(KeyEvent.KEYCODE_PAGE_UP, rtl))
            assertEquals(ReaderCommand.NEXT, key(KeyEvent.KEYCODE_SPACE, rtl))
            assertEquals(ReaderCommand.PREVIOUS, key(KeyEvent.KEYCODE_SPACE, rtl, shift = true))
        }
    }

    @Test
    fun volumeKeysAreOursOnlyWhenAsked() {
        assertNull(key(KeyEvent.KEYCODE_VOLUME_DOWN))
        assertNull(key(KeyEvent.KEYCODE_VOLUME_UP))
        assertEquals(ReaderCommand.NEXT, key(KeyEvent.KEYCODE_VOLUME_DOWN, volume = true))
        assertEquals(ReaderCommand.PREVIOUS, key(KeyEvent.KEYCODE_VOLUME_UP, volume = true))
        assertEquals(ReaderCommand.NEXT, key(KeyEvent.KEYCODE_VOLUME_DOWN, webtoon = true, volume = true))
    }

    @Test
    fun inAWebtoonOnlyHomeAndEndAreOurs() {
        assertEquals(ReaderCommand.FIRST, key(KeyEvent.KEYCODE_MOVE_HOME, webtoon = true))
        assertEquals(ReaderCommand.LAST, key(KeyEvent.KEYCODE_MOVE_END, webtoon = true))
        assertNull(key(KeyEvent.KEYCODE_DPAD_RIGHT, webtoon = true))
        assertNull(key(KeyEvent.KEYCODE_SPACE, webtoon = true))
        assertNull(key(KeyEvent.KEYCODE_A))
    }

    // --- widths and preloading -----------------------------------------------------------------

    @Test
    fun widthsRoundUpToAStep() {
        assertEquals(320, bucketWidth(1f))
        assertEquals(320, bucketWidth(320f))
        assertEquals(480, bucketWidth(321f))
        assertEquals(1280, bucketWidth(1200f))
        assertEquals(3200, bucketWidth(3200f))
        assertEquals(0, bucketWidth(3201f)) // larger than every step: the original
        assertEquals(320, bucketWidth(Float.NaN))
        assertEquals(320, bucketWidth(-5f))
    }

    @Test
    fun widthFollowsFitAndDensity() {
        // a 411 x 800 dp phone at 2.625x: 1079 px wide for fit width
        assertEquals(1280, requestWidthPx(PageFit.WIDTH, 411f, 800f, 2.625f))
        // fit screen: height 800 * 0.7 = 560 dp < 411? no: min(411, 560) = 411 -> same
        assertEquals(1280, requestWidthPx(PageFit.SCREEN, 411f, 800f, 2.625f))
        // landscape 800 x 411: a page fitted to the screen is limited by the height, 411 * 0.7 = 288 dp
        assertEquals(640, requestWidthPx(PageFit.SCREEN, 800f, 411f, 2f, aspect = 0.7f))
        // a spread splits the width: 640 dp each, but the height limits it to 800 * 0.7 = 560 dp (1120 px)
        assertEquals(1280, requestWidthPx(PageFit.SCREEN, 1280f, 800f, 2f, across = 2, aspect = 0.7f))
        // fit width ignores the height
        assertEquals(1280, requestWidthPx(PageFit.WIDTH, 640f, 100f, 2f))
        assertEquals(0, requestWidthPx(PageFit.ORIGINAL, 411f, 800f, 2f))
    }

    @Test
    fun densityIsCappedAtThree() {
        assertEquals(1280, requestWidthPx(PageFit.WIDTH, 411f, 800f, 4f)) // 411 * 3 = 1233
        assertEquals(480, requestWidthPx(PageFit.WIDTH, 411f, 800f, 0.5f)) // treated as 1x
    }

    @Test
    fun aMaximumWidthCapsTheRequest() {
        assertEquals(1280, requestWidthPx(PageFit.WIDTH, 1280f, 800f, 1f))
        assertEquals(1024, requestWidthPx(PageFit.WIDTH, 1280f, 800f, 1f, maxWidthDp = 840f))
    }

    @Test
    fun preloadsTheNextThreeThenThePreviousOne() {
        val spreads = buildSpreads(10, double = false)
        assertEquals(listOf(5, 6, 7, 3), preloadPages(spreads, 4))
    }

    @Test
    fun preloadStopsAtTheEnds() {
        val spreads = buildSpreads(5, double = false)
        assertEquals(listOf(1, 2, 3), preloadPages(spreads, 0))
        assertEquals(listOf(3), preloadPages(spreads, 4))
        assertEquals(emptyList<Int>(), preloadPages(emptyList(), 0))
        assertEquals(emptyList<Int>(), preloadPages(spreads, 9))
    }

    @Test
    fun preloadAfterASpreadStartsPastItsLastPage() {
        val spreads = buildSpreads(10, double = true) // [0] [1,2] [3,4] [5,6] [7,8] [9]
        assertEquals(listOf(5, 6, 7, 2), preloadPages(spreads, 2))
    }

    @Test
    fun theLedgerQueuesAPageOncePerWidth() {
        val ledger = PreloadLedger(limit = 3)
        assertTrue(ledger.markNew(1, 800))
        assertFalse(ledger.markNew(1, 800))
        assertTrue(ledger.markNew(1, 1024))
        assertTrue(ledger.markNew(2, 800))
        assertTrue(ledger.markNew(3, 800)) // pushes the oldest (1, 800) out
        assertTrue(ledger.markNew(1, 800))
    }

    // --- webtoon -------------------------------------------------------------------------------

    private fun items(vararg o: Triple<Int, Int, Int>) = o.map { VisibleItem(it.first, it.second, it.third) }

    @Test
    fun atTheTopTheFirstPageIsCurrent() {
        assertEquals(0, webtoonVisiblePage(items(Triple(0, 0, 3000), Triple(1, 3000, 3000)), 1000, 10))
    }

    @Test
    fun thePageUnderTheReadingLineIsCurrent() {
        // viewport 1000: the line is at 400. Page 3 starts at -2900 (ends at 100), page 4 at 100.
        val visible = items(Triple(3, -2900, 3000), Triple(4, 100, 3000))
        assertEquals(4, webtoonVisiblePage(visible, 1000, 10))
        // page 4 starts at 600, below the line: still page 3
        val visible2 = items(Triple(3, -2400, 3000), Triple(4, 600, 3000))
        assertEquals(3, webtoonVisiblePage(visible2, 1000, 10))
    }

    @Test
    fun whenTheEndOfTheLastPageIsInViewItIsCurrent() {
        // the last page (9) starts above the viewport and ends inside it, before the line crossed page 8
        val visible = items(Triple(8, -2990, 3000), Triple(9, 10, 500))
        assertEquals(9, webtoonVisiblePage(visible, 1000, 10))
    }

    @Test
    fun theEndCardDoesNotCountAsAPage() {
        val visible = items(Triple(9, -1500, 3000), Triple(10, 1500, 400))
        assertEquals(9, webtoonVisiblePage(visible, 1000, 10))
        assertNull(webtoonVisiblePage(items(Triple(10, 0, 400)), 1000, 10))
    }

    @Test
    fun nothingLaidOutIsNoPage() {
        assertNull(webtoonVisiblePage(emptyList(), 1000, 10))
    }

    @Test
    fun aTallPageCoveringTheViewportIsCurrent() {
        assertEquals(5, webtoonVisiblePage(items(Triple(5, -1200, 5000)), 1000, 10))
    }

    // --- motion --------------------------------------------------------------------------------

    @Test
    fun animationsOffMeansReducedMotion() {
        assertTrue(isReducedMotion(0f))
        assertFalse(isReducedMotion(1f))
        assertFalse(isReducedMotion(0.5f))
    }

    @Test
    fun pageInfoKnowsLandscapeAndAspect() {
        assertTrue(PageInfo(0, "a", 1600, 1000).isLandscape)
        assertFalse(PageInfo(0, "a", 1000, 1600).isLandscape)
        assertFalse(PageInfo(0, "a", null, null).isLandscape)
        assertEquals(0.625f, PageInfo(0, "a", 1000, 1600).aspectRatio!!, 1e-6f)
        assertNull(PageInfo(0, "a", 0, 1600).aspectRatio)
    }
}
