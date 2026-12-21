package app.moreader.feature.comic

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import coil3.size.Dimension
import coil3.size.Precision
import coil3.size.Scale
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** How big a page may be decoded: the size the reader asks Coil for, and what Coil then really produces. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36])
class PageDecodeTest {
    private val context: Context = ApplicationProvider.getApplicationContext()

    private fun px(size: coil3.size.Size): Pair<Int, Int> = (size.width as Dimension.Pixels).px to (size.height as Dimension.Pixels).px

    private fun bytes(size: coil3.size.Size): Long = px(size).let { (w, h) -> w.toLong() * h * 4 }

    @Test fun `a normal page is asked for at the width the screen shows it`() {
        val (w, h) = px(PageDecode.size(1080, PageInfo(0, "p", 1000, 1500)))
        assertEquals(1080, w)
        assertEquals(1620, h)
    }

    @Test fun `a webtoon strip is scaled down to the budget, keeping its shape and never wider than asked`() {
        // 800 x 30000 at 1080 px wide would be 1080 x 40500 x 4 = 175 MB
        val size = PageDecode.size(1080, PageInfo(0, "strip", 800, 30000))
        val (w, h) = px(size)
        assertTrue("$w x $h = ${bytes(size)} bytes", bytes(size) <= PageDecode.BUDGET_BYTES)
        assertTrue(w <= 1080)
        assertEquals("same shape", 800.0 / 30000, w.toDouble() / h, 0.002)
        assertTrue("uses most of the budget, not a thumbnail", bytes(size) > PageDecode.BUDGET_BYTES * 9 / 10)
    }

    @Test fun `a page of unknown shape gets a box as wide as asked and as tall as the budget allows`() {
        val size = PageDecode.size(1080, null)
        val (w, h) = px(size)
        assertEquals(1080, w)
        assertTrue(bytes(size) <= PageDecode.BUDGET_BYTES)
        assertEquals(PageDecode.BUDGET_BYTES / 4 / 1080, h.toLong())
    }

    @Test fun `the original size is kept when it fits the budget and scaled down when it does not`() {
        assertEquals(1200 to 1800, px(PageDecode.size(0, PageInfo(0, "p", 1200, 1800))))
        val big = PageDecode.size(0, PageInfo(0, "p", 6000, 9000))
        assertTrue(bytes(big) <= PageDecode.BUDGET_BYTES)
        assertEquals(6000.0 / 9000, px(big).let { it.first.toDouble() / it.second }, 0.002)
        // unknown original: a square box of the budget's area
        val unknown = PageDecode.size(0, null)
        assertTrue(bytes(unknown) <= PageDecode.BUDGET_BYTES)
        assertTrue(px(unknown).first > 2000)
    }

    @Test fun `extreme shapes stay valid and within the budget`() {
        for (page in listOf(PageInfo(0, "a", 1, 1_000_000), PageInfo(0, "b", 100_000, 1), PageInfo(0, "c", 20_000, 200_000))) {
            for (width in listOf(0, 1, 360, 4096)) {
                val size = PageDecode.size(width, page)
                val (w, h) = px(size)
                assertTrue("$page @$width -> $w x $h", w >= 1 && h >= 1)
                // a 1-pixel-wide strip cannot be smaller than one pixel per row; everything else is under the budget
                assertTrue("$page @$width -> $w x $h", bytes(size) <= PageDecode.BUDGET_BYTES || w == 1 || h == 1)
            }
        }
    }

    @Test fun `the request asks coil for that box, inexact and fitted`() =
        runBlocking {
            // Coil 3.6.3's decoder scales only down in this mode (`isSampled = multiplier < 1`; EXACT would
            // enlarge a page narrower than the box), and FIT keeps a cropped thumbnail from filling the box
            val strip = PageInfo(0, "strip", 800, 30000)
            val request = pageRequest(context, "page/1", 1080, strip)
            assertEquals(Precision.INEXACT, request.precision)
            assertEquals(Scale.FIT, request.scale)
            assertEquals(PageDecode.size(1080, strip), request.sizeResolver.size())
            assertEquals(PageDecode.size(0, null), pageRequest(context, "page/1", 0).sizeResolver.size())
            // displayed and preloaded requests agree, so they share one memory-cache entry
            assertEquals(request.sizeResolver.size(), pageRequest(context, "page/1", 1080, strip).sizeResolver.size())
        }
}
