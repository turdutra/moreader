package app.moreader.feature.comic

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ZoomMathTest {
    private val w = 1000f
    private val h = 800f

    @Test
    fun pinchingAroundTheCentreOnlyScales() {
        val z = zoomBy(Zoom(), 2f, 0f, 0f, 0f, 0f, w, h)
        assertEquals(Zoom(2f, 0f, 0f), z)
        assertTrue(z.zoomed)
    }

    @Test
    fun theContentUnderTheFingersStaysThere() {
        // centroid 200 px right of the centre; content point q = 200 at scale 1
        val z = zoomBy(Zoom(), 2f, 200f, 0f, 0f, 0f, w, h)
        // screen = q * scale + offset = 200 * 2 + offset must still be 200
        assertEquals(200f, 200f * z.scale + z.offsetX, 1e-3f)
    }

    @Test
    fun theScaleIsClampedBetweenOneAndTheMaximum() {
        assertEquals(ZOOM_MAX, zoomBy(Zoom(), 100f, 0f, 0f, 0f, 0f, w, h).scale, 0f)
        assertEquals(Zoom(), zoomBy(Zoom(2f, 10f, 10f), 0.01f, 0f, 0f, 0f, 0f, w, h))
    }

    @Test
    fun panningCannotLeaveThePicture() {
        val z = zoomBy(Zoom(2f, 0f, 0f), 1f, 0f, 0f, 9999f, -9999f, w, h)
        assertEquals(w * (2f - 1f) / 2f, z.offsetX, 1e-3f)
        assertEquals(-h * (2f - 1f) / 2f, z.offsetY, 1e-3f)
    }

    @Test
    fun zoomingOutRecentresTheOffset() {
        val z = zoomBy(Zoom(2f, 400f, 300f), 0.5f, 0f, 0f, 0f, 0f, w, h)
        assertEquals(Zoom(), z)
    }

    @Test
    fun doubleTapZoomsInOnTheTapThenOut() {
        val zoomedIn = doubleTapZoom(Zoom(), 100f, 0f, w, h)
        assertEquals(DOUBLE_TAP_ZOOM, zoomedIn.scale, 0f)
        assertEquals(100f, 100f * zoomedIn.scale + zoomedIn.offsetX, 1e-3f)
        assertEquals(Zoom(), doubleTapZoom(zoomedIn, 0f, 0f, w, h))
    }

    @Test
    fun aTinyScaleIsNotZoomed() {
        assertFalse(Zoom(1.005f).zoomed)
        assertTrue(Zoom(1.5f).zoomed)
    }
}
