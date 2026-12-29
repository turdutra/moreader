package app.moreader.feature.reader.readium

import android.content.Context
import android.graphics.Bitmap
import androidx.test.core.app.ApplicationProvider
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.readium.r2.shared.util.pdf.PdfDocument
import org.robolectric.RobolectricTestRunner

/** PDFium itself is native code that only runs on a phone. */
@RunWith(RobolectricTestRunner::class)
class LeanPdfTest {
    @Test fun `a PDF says all it knows but draws no cover`() =
        runBlocking {
            var closed = false
            val document =
                object : PdfDocument {
                    override val pageCount = 340
                    override val title = "A PDF"
                    override val outline = listOf(PdfDocument.OutlineNode("One", 1, emptyList()))

                    override suspend fun cover(context: Context): Bitmap? = throw AssertionError("68 MB for nothing")

                    override fun close() {
                        closed = true
                    }
                }
            val lean = WithoutCover(document)
            assertNull(lean.cover(ApplicationProvider.getApplicationContext()))
            assertEquals(340, lean.pageCount)
            assertEquals("A PDF", lean.title)
            assertEquals(document.outline, lean.outline)
            lean.close()
            assertTrue(closed)
        }
}
