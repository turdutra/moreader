package app.moreader

import android.app.ActivityManager
import android.content.Context
import androidx.test.core.app.ApplicationProvider
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class ImageMemoryTest {
    private val context: Context = ApplicationProvider.getApplicationContext()

    @Test fun `the page and cover caches together stay within a quarter of the heap class`() {
        val heap = context.getSystemService(ActivityManager::class.java).memoryClass * 1024L * 1024L
        val pages = ImageMemory.pages(context).maxSize
        val covers = ImageMemory.covers(context).maxSize
        assertTrue("pages $pages covers $covers heap $heap", pages > 0 && covers > 0)
        assertTrue("pages ${pages.toDouble() / heap}", pages <= heap * ImageMemory.PAGES_PERCENT + 1)
        assertTrue("covers ${covers.toDouble() / heap}", covers <= heap * ImageMemory.COVERS_PERCENT + 1)
        assertTrue("together under 25% (Coil's default for ONE loader)", pages + covers <= heap * 0.25 + 1)
        assertEquals(0.25, ImageMemory.TOTAL_PERCENT, 1e-9)
    }
}
