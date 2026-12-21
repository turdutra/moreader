package app.moreader.journal

import android.graphics.Bitmap
import app.moreader.data.journal.Clipping
import app.moreader.data.journal.PageRect
import app.moreader.data.model.ClippingKind
import app.moreader.data.model.ItemKind
import app.moreader.ui.clippings.ClippingPicture
import app.moreader.ui.clippings.ClippingPictures
import app.moreader.ui.clippings.PageBitmaps
import app.moreader.ui.clippings.PictureCache
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import java.util.concurrent.atomic.AtomicInteger

/** The pictures of page clippings: card sized, cached within a bound, few at a time, no book fetched unasked. */
@RunWith(RobolectricTestRunner::class)
class ClippingPicturesTest {
    private class Pages(
        var here: Boolean = true,
        var fail: Boolean = false,
    ) : PageBitmaps {
        val widths = mutableListOf<Int>()
        var fetched = 0
        val atOnce = AtomicInteger()
        val most = AtomicInteger()

        override suspend fun page(
            itemId: Long,
            kind: ItemKind,
            pageIndex: Int,
            width: Int,
        ): Bitmap {
            val now = atOnce.incrementAndGet()
            most.accumulateAndGet(now, ::maxOf)
            delay(30)
            atOnce.decrementAndGet()
            if (fail) throw OutOfMemoryError("too big")
            synchronized(widths) { widths += width }
            return Bitmap.createBitmap(width, width * 3 / 2, Bitmap.Config.ARGB_8888)
        }

        override suspend fun isHere(
            itemId: Long,
            kind: ItemKind,
        ) = here

        override suspend fun fetch(
            itemId: Long,
            kind: ItemKind,
        ): Boolean {
            fetched++
            here = true
            return true
        }
    }

    private fun clipping(
        page: Int,
        rect: PageRect? = null,
    ) = Clipping("c$page", 3, 5, ItemKind.Pdf, ClippingKind.Region, null, null, null, page, rect, null, null, 1)

    @Test fun `a book that is not here is fetched only when asked`() =
        runBlocking {
            val pages = Pages(here = false)
            val pictures = ClippingPictures(pages, PictureCache())
            assertEquals(ClippingPicture.NotHere, pictures.load(clipping(0), 400, download = false))
            assertEquals(0, pages.fetched)
            assertTrue(pictures.load(clipping(0), 400, download = true) is ClippingPicture.Ready)
            assertEquals(1, pages.fetched)
        }

    @Test fun `pictures are the size of the card and made once`() =
        runBlocking {
            val pages = Pages()
            val pictures = ClippingPictures(pages, PictureCache())
            val half = clipping(0, PageRect(0.0, 0.0, 0.5, 0.5))
            val first = pictures.load(half, 390, download = false) as ClippingPicture.Ready
            assertEquals(400, first.bitmap.width)
            // The page is decoded just wide enough for the region to fill the card.
            assertEquals(listOf(800), pages.widths)
            pictures.load(half, 395, download = false)
            assertEquals(1, pages.widths.size)
        }

    @Test fun `at most two pages are decoded at once, and running out of memory is not a crash`() =
        runBlocking {
            val pages = Pages()
            val pictures = ClippingPictures(pages, PictureCache())
            (0 until 6).map { async(Dispatchers.Default) { pictures.load(clipping(it), 200, download = false) } }.awaitAll()
            assertEquals(6, pages.widths.size)
            assertTrue("decoded ${pages.most.get()} at once", pages.most.get() <= 2)
            pages.fail = true
            assertEquals(ClippingPicture.Unavailable, pictures.load(clipping(9), 200, download = false))
        }

    @Test fun `the cache holds no more than its bound`() {
        val cache = PictureCache(maxBytes = 100 * 100 * 4 * 2)
        repeat(3) { cache.put("p$it", Bitmap.createBitmap(100, 100, Bitmap.Config.ARGB_8888)) }
        assertEquals(null, cache["p0"])
        assertTrue(cache["p2"] != null)
    }
}
