package app.moreader.journal

import app.moreader.data.journal.Bounds
import app.moreader.data.journal.CropHandle
import app.moreader.data.journal.MIN_REGION
import app.moreader.data.journal.PageRect
import app.moreader.data.journal.PixelRect
import app.moreader.data.journal.cropPixels
import app.moreader.data.journal.drag
import app.moreader.data.journal.fittedBounds
import app.moreader.data.journal.handleAt
import org.junit.Assert.assertEquals
import org.junit.Test

/** The arithmetic of page regions: fractions of the page, pixels of an image, and the dragged frame. */
class CropMathTest {
    private fun assertRect(
        expected: PageRect,
        actual: PageRect,
    ) {
        assertEquals(expected.x, actual.x, 1e-9)
        assertEquals(expected.y, actual.y, 1e-9)
        assertEquals(expected.w, actual.w, 1e-9)
        assertEquals(expected.h, actual.h, 1e-9)
    }

    @Test fun `a region becomes the pixels of whatever size the page image has`() {
        val rect = PageRect(0.25, 0.5, 0.5, 0.25)
        assertEquals(PixelRect(300, 900, 600, 450), cropPixels(rect, 1200, 1800))
        assertEquals(PixelRect(25, 75, 50, 38), cropPixels(rect, 100, 150))
        assertEquals(PixelRect(0, 0, 1200, 1800), cropPixels(PageRect.WHOLE, 1200, 1800))
        // Never outside the image, never empty.
        assertEquals(PixelRect(9, 9, 1, 1), cropPixels(PageRect(0.999, 0.999, 0.001, 0.001), 10, 10))
    }

    @Test fun `the page is fitted and centred`() {
        assertEquals(Bounds(50f, 0f, 100f, 200f), fittedBounds(200f, 200f, 500f, 1000f))
        assertEquals(Bounds(0f, 75f, 200f, 50f), fittedBounds(200f, 200f, 400f, 100f))
        assertEquals(Bounds(0f, 0f, 0f, 0f), fittedBounds(0f, 100f, 10f, 10f))
    }

    @Test fun `corners resize, the middle moves, and the frame stays on the page`() {
        assertRect(PageRect(0.1, 0.2, 0.9, 0.8), drag(PageRect.WHOLE, CropHandle.TopLeft, 0.1, 0.2))
        assertRect(PageRect(0.0, 0.0, 0.6, 0.7), drag(PageRect.WHOLE, CropHandle.BottomRight, -0.4, -0.3))
        assertRect(PageRect(0.0, 0.0, 1.0, 1.0), drag(PageRect.WHOLE, CropHandle.BottomRight, 0.4, 0.3))
        val box = PageRect(0.2, 0.2, 0.5, 0.5)
        assertRect(PageRect(0.5, 0.0, 0.5, 0.5), drag(box, CropHandle.Move, 0.9, -0.9))
        // A side never gets smaller than the minimum.
        assertRect(PageRect(0.7 - MIN_REGION, 0.2, MIN_REGION, 0.5), drag(box, CropHandle.TopLeft, 0.9, 0.0))
    }

    @Test fun `a finger near a corner takes it, elsewhere it takes the frame`() {
        val box = PageRect(0.2, 0.2, 0.5, 0.5)
        assertEquals(CropHandle.TopLeft, handleAt(box, 0.21, 0.19, 0.05, 0.05))
        assertEquals(CropHandle.BottomRight, handleAt(box, 0.72, 0.68, 0.05, 0.05))
        assertEquals(CropHandle.TopRight, handleAt(box, 0.7, 0.2, 0.05, 0.05))
        assertEquals(CropHandle.Move, handleAt(box, 0.45, 0.45, 0.05, 0.05))
    }
}
