package app.moreader.feature.comic

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.test.core.app.ApplicationProvider
import coil3.ImageLoader
import coil3.asImage
import coil3.test.FakeImageLoaderEngine
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** Where a part of a page is drawn, in the pixels that come out: a half or a page without its borders fills the width. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36])
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class PagePlaceTest {
    @get:Rule val rule = createComposeRule()
    private val context: Context = ApplicationProvider.getApplicationContext()

    /** A page of 400 by 300: [colours] from left to right, each up to its share of the width. */
    private fun page(vararg colours: Pair<Float, Int>): Bitmap {
        val bitmap = Bitmap.createBitmap(400, 300, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(bitmap)
        var from = 0f
        for ((to, colour) in colours) {
            canvas.drawRect(from * 400, 0f, to * 400, 300f, Paint().apply { color = colour })
            from = to
        }
        return bitmap
    }

    /** The colours of the middle line of a screen of 200 by 400 that shows [view] of [bitmap], at the edges and between. */
    private fun shown(
        bitmap: Bitmap,
        view: PageBox,
    ): List<Int> {
        val loader =
            ImageLoader
                .Builder(context)
                .components { add(FakeImageLoaderEngine.Builder().default(bitmap.asImage()).build()) }
                .build()
        rule.setContent {
            val side = with(LocalDensity.current) { 200.toDp() to 400.toDp() }
            Box(Modifier.size(side.first, side.second).testTag("screen")) {
                PageImage(
                    model = "page",
                    widthPx = 400,
                    page = null,
                    imageLoader = loader,
                    palette = ReaderTheme.NIGHT.palette(),
                    contentScale = ViewScale(view),
                    alignment = ViewAlignment(view, Alignment.Center),
                    modifier = Modifier.fillMaxSize(),
                )
            }
        }
        rule.waitForIdle()
        val screen = rule.onNodeWithTag("screen").captureToImage().asAndroidBitmap()
        return listOf(3, 60, 100, 140, 196).map { screen.getPixel(it, 200) }
    }

    @Test fun `the left half of a wide page fills the width`() {
        val colours = shown(page(0.5f to Color.RED, 1f to Color.BLUE), PageBox(0f, 0f, 0.5f, 1f))
        assertEquals(List(5) { Color.RED }, colours)
    }

    @Test fun `and so does the right half`() {
        val colours = shown(page(0.5f to Color.RED, 1f to Color.BLUE), PageBox(0.5f, 0f, 0.5f, 1f))
        assertEquals(List(5) { Color.BLUE }, colours)
    }

    @Test fun `a page with one border only is where it was without it`() {
        val colours = shown(page(0.3f to Color.WHITE, 1f to Color.BLUE), PageBox(0.3f, 0f, 0.7f, 1f))
        assertEquals(List(5) { Color.BLUE }, colours)
    }
}
