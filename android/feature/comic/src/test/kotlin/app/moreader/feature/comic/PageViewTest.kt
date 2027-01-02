package app.moreader.feature.comic

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import androidx.test.core.app.ApplicationProvider
import coil3.ImageLoader
import coil3.request.SuccessResult
import kotlinx.coroutines.runBlocking
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.io.File

/** Borders, halves, places, colours (the table of fixtures/comic-view.json, as the web reader) and strips (ADR 0039 slice 8). */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36])
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class PageViewTest {
    @get:Rule val folder = TemporaryFolder()
    private val context: Context = ApplicationProvider.getApplicationContext()
    private val table =
        JSONObject(listOf("../../../fixtures", "../fixtures").map { File(it, "comic-view.json") }.first { it.isFile }.readText())

    private fun cases(name: String) = table.getJSONArray(name).let { a -> List(a.length()) { a.get(it) } }

    private fun JSONArray.floats() = FloatArray(length()) { getDouble(it).toFloat() }

    private fun JSONArray.box() = floats().let { PageBox(it[0], it[1], it[2], it[3]) }

    private fun assertBox(name: String, expected: PageBox, actual: PageBox) {
        assertEquals("$name x", expected.x, actual.x, 0.001f)
        assertEquals("$name y", expected.y, actual.y, 0.001f)
        assertEquals("$name w", expected.w, actual.w, 0.001f)
        assertEquals("$name h", expected.h, actual.h, 0.001f)
    }

    /** The page of a case: its background, the painted rectangles, and noise that is the same everywhere it is made. */
    private fun pixels(case: JSONObject): IntArray {
        val w = case.getInt("width")
        val h = case.getInt("height")
        val noise = case.getInt("noise")
        val paint = case.getJSONArray("paint").let { a -> List(a.length()) { a.getJSONObject(it) } }
        return IntArray(w * h) { i ->
            val x = i % w
            val y = i / w
            var rgb = case.getJSONArray("bg")
            for (p in paint) {
                val r = p.getJSONArray("rect")
                if (x >= r.getInt(0) && x < r.getInt(0) + r.getInt(2) && y >= r.getInt(1) && y < r.getInt(1) + r.getInt(3)) {
                    rgb = p.getJSONArray("rgb")
                }
            }
            val off = if (noise == 0) 0 else (x * 7 + y * 13) % (2 * noise + 1) - noise
            Color.rgb(
                (rgb.getInt(0) + off).coerceIn(0, 255),
                (rgb.getInt(1) + off).coerceIn(0, 255),
                (rgb.getInt(2) + off).coerceIn(0, 255),
            )
        }
    }

    @Test fun `borders are found as the table says`() {
        for (case in cases("borders").map { it as JSONObject }) {
            val w = case.getInt("width")
            val h = case.getInt("height")
            val cut = case.getJSONArray("cut").floats()
            val expected = PageBox(cut[0] / w, cut[1] / h, (w - cut[0] - cut[2]) / w, (h - cut[1] - cut[3]) / h)
            assertBox(case.getString("name"), expected, findContent(pixels(case), w, h))
        }
    }

    @Test fun `wide pages, their halves and the order of pages on screen`() {
        for (case in cases("wide").map { it as JSONArray }) {
            val aspect = if (case.isNull(0)) null else case.getDouble(0).toFloat()
            assertEquals("$aspect", case.getBoolean(1), isWide(aspect))
        }
        for (case in cases("halves").map { it as JSONObject }) {
            val half = halfBox(case.getJSONArray("box").box(), case.getBoolean("second"), case.getBoolean("rtl"))
            assertBox(case.toString(), case.getJSONArray("half").box(), half)
        }
        for (case in cases("order").map { it as JSONObject }) {
            val wide = case.getJSONArray("wide").let { a -> List(a.length()) { a.getInt(it) } }
            val spreads = buildSpreads(case.getInt("count"), double = false, split = { it in wide })
            val expected = case.getJSONArray("spreads")
            assertEquals(expected.length(), spreads.size)
            spreads.indices.forEach { i ->
                val e = expected.getJSONArray(i)
                assertEquals(e.getInt(0), spreads[i].single())
                assertEquals(if (e.isNull(1)) null else e.getInt(1), halfOf(spreads, i))
            }
        }
        // Two pages side by side are never split.
        assertEquals(listOf(listOf(0), listOf(1)), buildSpreads(2, double = true, split = { true }))
    }

    @Test fun `places are those of the whole page, both ways`() {
        for (case in cases("coords").map { it as JSONObject }) {
            val view = case.getJSONArray("view").box()
            val rect = case.getJSONArray("rect").box()
            val shown = toShown(rect, view)
            if (case.isNull("shown")) {
                assertNull(shown)
            } else {
                assertBox(case.toString(), case.getJSONArray("shown").box(), shown!!)
                // What is on the part shown, said in the page's terms again.
                val back = toWhole(shown, view)
                assertBox(case.toString(), toWhole(toShown(back, view)!!, view), back)
            }
        }
        val view = PageBox(0.1f, 0.2f, 0.4f, 0.5f)
        val rect = PageBox(0.2f, 0.3f, 0.1f, 0.2f)
        assertBox("round trip", rect, toWhole(toShown(rect, view)!!, view))
        assertTrue(isInSecondHalf(PageBox(0.7f, 0f, 0.1f, 0.1f), PageBox.WHOLE, rtl = false))
        assertTrue(!isInSecondHalf(PageBox(0.7f, 0f, 0.1f, 0.1f), PageBox.WHOLE, rtl = true))
    }

    @Test fun `colours are those of the web reader's filter`() {
        for (case in cases("tones").map { it as JSONObject }) {
            val m = toneMatrix(case.getInt("brightness"), case.getInt("warmth"), case.getBoolean("grey"))
            val rgb = case.getJSONArray("rgb").floats()
            val out = case.getJSONArray("out").floats()
            for (row in 0 until 3) {
                val v = if (m == null) rgb[row] else minOf(255f, (0 until 3).fold(0f) { s, k -> s + m[row * 5 + k] * rgb[k] })
                assertEquals("$case $row", out[row], v, 0.05f)
            }
        }
        assertNull(toneMatrix(100, 0, false))
    }

    @Test fun `a tall page gets a limit by the device and is decoded at the width shown`() {
        val mb = 1024L * 1024
        assertEquals(128 * mb, tallLimitBytes(256, lowRam = false))
        assertEquals(192 * mb, tallLimitBytes(512, lowRam = false))
        assertEquals(PageDecode.BUDGET_BYTES, tallLimitBytes(48, lowRam = false))
        assertEquals(PageDecode.BUDGET_BYTES, tallLimitBytes(512, lowRam = true))
        // The whole page counts: 800x30000 at its own width is 92 MB, more than it has is never asked.
        assertEquals(800 to 30000, tallTarget(800, 30000, 1280, 128 * mb))
        val scaled = tallTarget(800, 30000, 800, 48 * mb)!!
        assertTrue("$scaled", scaled.first * scaled.second * 4L <= 48 * mb && scaled.first > 550)
        assertNull("not tall", tallTarget(3000, 4500, 3000, 128 * mb))
        assertNull("fits as any page does", tallTarget(800, 3000, 800, 128 * mb))
        val strips = strips(800, 30000)
        assertTrue(strips.all { (it.bottom - it.top) * 800 * 4L <= STRIP_BYTES })
        assertEquals(30000, strips.sumOf { it.bottom - it.top })
        assertTrue(strips.zipWithNext().all { (a, b) -> a.bottom == b.top })
    }

    @Test fun `strips are decoded in blocks of at most 32 MB, each region once`() {
        // 800x30000: 12 strips of 8 MB, 4 to a region.
        assertEquals(listOf(4, 4, 4), blocks(800, 30000).map { it.size })
        assertEquals(1, blocks(1000, 1000).size)
        for ((w, h, decoded) in listOf(Triple(800, 30000, 800), Triple(668, 25050, 800), Triple(1000, 9000, 1999), Triple(5000, 20000, 9999))) {
            val blocks = blocks(w, h, decoded)
            // Every strip once and in order, so that the blocks end where strips end.
            assertEquals(strips(w, h), blocks.flatten())
            assertTrue(blocks.zipWithNext().all { (a, b) -> a.last().bottom == b.first().top })
            for (block in blocks) {
                val region = 4.0 * decoded * (block.last().bottom - block.first().top) * decoded / w
                assertTrue("$w x $h from $decoded: $region", region <= BLOCK_BYTES || block.size == 1)
            }
        }
        // Scaled down from a wider page a region holds more of it: fewer strips to a block.
        assertEquals(listOf(2, 2, 2, 2), blocks(668, 25050, 800).map { it.size })
    }

    /** Every row its own colour, so that a row that is lost, doubled or moved shows. */
    private fun rowsFile(width: Int, height: Int): File {
        val bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(bitmap)
        val paint = Paint()
        for (y in 0 until height) {
            paint.color = Color.rgb(y % 251, y * 255 / height, 100)
            canvas.drawRect(0f, y.toFloat(), width.toFloat(), y + 1f, paint)
        }
        return folder.newFile("rows.png").also { f -> f.outputStream().use { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) } }
    }

    private fun drawn(image: StripImage): Bitmap =
        Bitmap.createBitmap(image.width, image.height, Bitmap.Config.ARGB_8888).also { image.draw(Canvas(it)) }

    @Test fun `no row is lost or moved where two blocks meet`() {
        val image = load(rowsFile(1000, 9000), 128L * 1024 * 1024) as StripImage
        assertEquals(2, blocks(1000, 9000).size)
        assertTrue(image.strips.all { !it.isMutable && it.allocationByteCount <= STRIP_BYTES })
        val page = drawn(image)
        val wrong = (0 until 9000).filter { page.getPixel(500, it) != Color.rgb(it % 251, it * 255 / 9000, 100) }
        assertEquals(emptyList<Int>(), wrong.take(5))
    }

    @Test fun `a page scaled down keeps its rows in place where blocks meet`() {
        val file = rowsFile(1200, 12000)
        val request = pageRequest(context, file, 1000, PageInfo(0, "p", 1200, 12000), tallLimit = 128L * 1024 * 1024)
        val image = runBlocking { (ImageLoader(context).execute(request) as SuccessResult).image } as StripImage
        assertEquals(1000 to 10000, image.width to image.height)
        assertTrue(blocks(1000, 10000, 1200).size > 2)
        val page = drawn(image)
        // The green climbs with the row: nowhere does it jump, also not at a seam.
        val wrong = (0 until 10000).filter { kotlin.math.abs(Color.green(page.getPixel(500, it)) - it * 255 / 10000) > 2 }
        assertEquals(emptyList<Int>(), wrong.take(5))
    }

    /** A 1000x9000 page: 36 MB, more than the budget of a page. Bands of colour, and a line across. */
    private fun tallFile(): File {
        val bitmap = Bitmap.createBitmap(1000, 9000, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(bitmap)
        canvas.drawColor(Color.RED)
        canvas.drawRect(0f, 4500f, 1000f, 9000f, Paint().apply { color = Color.BLUE })
        canvas.drawRect(0f, 7000f, 1000f, 7001f, Paint().apply { color = Color.GREEN })
        return folder.newFile("tall.png").also { f -> f.outputStream().use { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) } }
    }

    private fun load(file: File, limit: Long) =
        runBlocking {
            val request = pageRequest(context, file, 1000, PageInfo(0, "p", 1000, 9000), tallLimit = limit)
            (ImageLoader(context).execute(request) as SuccessResult).image
        }

    @Test fun `a tall page comes in strips that keep every row`() {
        val image = load(tallFile(), 128L * 1024 * 1024)
        assertTrue("$image", image is StripImage)
        image as StripImage
        assertEquals(1000 to 9000, image.width to image.height)
        assertTrue(image.strips.size > 1)
        assertTrue(image.strips.all { !it.isMutable && it.allocationByteCount <= STRIP_BYTES })
        assertEquals(9000, image.strips.sumOf { it.height })
        // Drawn one below the other: the line of one pixel is where it was.
        val drawn = Bitmap.createBitmap(1000, 9000, Bitmap.Config.ARGB_8888)
        image.draw(Canvas(drawn))
        assertEquals(Color.RED, drawn.getPixel(500, 4499))
        assertEquals(Color.BLUE, drawn.getPixel(500, 4500))
        assertEquals(Color.GREEN, drawn.getPixel(500, 7000))
        assertEquals(Color.BLUE, drawn.getPixel(500, 7001))
    }

    @Test fun `above the limit a tall page is scaled down`() {
        val image = load(tallFile(), PageDecode.BUDGET_BYTES)
        println("scaled to ${image.width}x${image.height}")
        assertTrue("${image.width}x${image.height}", image.width in 900..999)
        assertTrue(image.size <= PageDecode.BUDGET_BYTES)
    }

    @Test fun `a page is looked at on a small copy`() {
        val bitmap = Bitmap.createBitmap(1000, 1500, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(bitmap)
        canvas.drawColor(Color.WHITE)
        canvas.drawRect(100f, 150f, 900f, 1350f, Paint().apply { color = Color.rgb(40, 90, 160) })
        val file = folder.newFile("page.png").also { f -> f.outputStream().use { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) } }
        val look = runBlocking { PageLooks.look(context, ImageLoader(context), file, "look-test") }
        assertNotNull(look)
        assertEquals(0.667f, look!!.aspect!!, 0.01f)
        assertEquals(0.1f, look.content.x, 0.015f)
        assertEquals(0.1f, look.content.y, 0.015f)
        assertEquals(0.8f, look.content.w, 0.03f)
        assertEquals(0.8f, look.content.h, 0.03f)
    }
}
