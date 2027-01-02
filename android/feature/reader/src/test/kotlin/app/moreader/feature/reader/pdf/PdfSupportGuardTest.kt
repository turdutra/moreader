package app.moreader.feature.reader.pdf

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class PdfSupportGuardTest {
    @get:Rule val folder = TemporaryFolder()

    @Test
    fun `the new view needs Android 11 with extension 13`() {
        assertFalse(PdfSupport.available(sdk = 26) { error("not asked below Android 11") })
        assertFalse(PdfSupport.available(sdk = 29) { error("not asked below Android 11") })
        assertFalse(PdfSupport.available(sdk = 34) { 12 })
        assertTrue(PdfSupport.available(sdk = 30) { 13 })
        assertTrue(PdfSupport.available(sdk = 36) { 18 })
    }

    private fun guard() = PdfGuard(folder.root.resolve("guard"))

    private val book by lazy { folder.newFile("book.pdf") }

    private val fine = PdfGuard.Verdict(simple = false, say = false)

    @Test
    fun `a book the app died with opens in the simple view, which is said once`() {
        guard().opening(book)
        // The app dies: nothing is left. A new process looks.
        assertEquals(PdfGuard.Verdict(simple = true, say = true), guard().check(book))
        assertEquals(PdfGuard.Verdict(simple = true, say = false), guard().check(book))
    }

    @Test
    fun `a book that was left, or a process ended in the background, is no failure`() {
        guard().opening(book)
        guard().left(book)
        assertEquals(fine, guard().check(book))
    }

    @Test
    fun `the new view can be tried again, and fail again`() {
        guard().failed(book)
        assertEquals(PdfGuard.Verdict(simple = true, say = true), guard().check(book))
        guard().tryAgain(book)
        assertEquals(fine, guard().check(book))
        guard().opening(book)
        assertEquals(PdfGuard.Verdict(simple = true, say = true), guard().check(book))
    }

    @Test
    fun `another book is not touched`() {
        guard().failed(book)
        assertEquals(fine, guard().check(folder.newFile("other.pdf")))
    }

    @Test
    fun `a locked or broken file is not the view's fault`() {
        assertFalse(blamesView(androidx.pdf.PdfPasswordException("locked")))
        assertFalse(blamesView(java.io.IOException("broken")))
        assertTrue(blamesView(android.os.DeadObjectException()))
    }
}
