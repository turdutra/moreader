package app.moreader.feature.reader.picture

import app.moreader.feature.reader.PageAction
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.ByteArrayOutputStream
import java.io.DataOutputStream
import java.io.File
import java.security.MessageDigest
import java.util.Base64
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream

class BookPicturesTest {
    @get:Rule val folder = TemporaryFolder()

    private val picture = ByteArray(3_000) { (it * 7).toByte() }
    private val other = ByteArray(3_000) { (it * 11).toByte() }

    private fun sha(bytes: ByteArray) = MessageDigest.getInstance("SHA-256").digest(bytes).joinToString("") { "%02x".format(it) }

    private fun palm(vararg records: ByteArray): File {
        val out = ByteArrayOutputStream()
        DataOutputStream(out).apply {
            write(ByteArray(76))
            writeShort(records.size)
            var at = 78 + records.size * 8
            for (record in records) {
                writeInt(at)
                writeInt(0)
                at += record.size
            }
            records.forEach { write(it) }
        }
        return folder.newFile().apply { writeBytes(out.toByteArray()) }
    }

    @Test fun `a mobi picture is the record with that size and hash`() {
        val book = palm(ByteArray(100), other, picture)
        assertArrayEquals(picture, BookPictures.find(book, fb2 = false, picture.size, sha(picture)))
        assertNull(BookPictures.find(book, fb2 = false, picture.size, sha(ByteArray(3_000))))
    }

    @Test fun `a file that is no palm database has no picture`() {
        val book = folder.newFile().apply { writeBytes(ByteArray(40) { -1 }) }
        assertNull(BookPictures.find(book, fb2 = false, 10, sha(ByteArray(10))))
    }

    private fun fb2(): String {
        fun encoded(bytes: ByteArray) = Base64.getMimeEncoder().encodeToString(bytes)
        return """<?xml version="1.0" encoding="windows-1251"?><FictionBook><body><p>Text</p></body>
            <binary id="a.png" content-type="image/png">${encoded(other)}</binary>
            <binary id="b.png" content-type="image/png">
            ${encoded(picture)}
            </binary></FictionBook>"""
    }

    @Test fun `an fb2 picture is decoded from its binary, zipped or not`() {
        val plain = folder.newFile("a.fb2").apply { writeText(fb2()) }
        assertArrayEquals(picture, BookPictures.find(plain, fb2 = true, picture.size, sha(picture)))

        val zipped = folder.newFile("a.fb2.zip")
        ZipOutputStream(zipped.outputStream()).use {
            it.putNextEntry(ZipEntry("a.fb2"))
            it.write(fb2().toByteArray())
        }
        assertArrayEquals(picture, BookPictures.find(zipped, fb2 = true, picture.size, sha(picture)))
    }

    @Test fun `a large picture is scaled down to the budget`() {
        assertEquals(1, sampleSize(1_000, 2_000))
        // 6000x8000 would be 192 MB; a quarter of the sides is 12 MB.
        assertEquals(4, sampleSize(6_000, 8_000))
    }

    @Test fun `ornaments are not enlarged`() {
        assertEquals(false, isWorthEnlarging(20f, 30f))
        assertEquals(false, isWorthEnlarging(300f, 20f))
        assertEquals(true, isWorthEnlarging(300f, 200f))
    }

    @Test fun `a page-wide picture still turns the page from its outer quarters`() {
        assertEquals(false, tapOpensPicture(PageAction.Next, pictureWidth = 900f, pageWidth = 1000f))
        assertEquals(true, tapOpensPicture(PageAction.ToggleChrome, pictureWidth = 900f, pageWidth = 1000f))
        assertEquals(true, tapOpensPicture(PageAction.Next, pictureWidth = 500f, pageWidth = 1000f))
    }

    @Test fun `the alt text is that of the picture on its page`() {
        val html = """<body><img src="../img/a.png" alt="Wrong"/><img src="../img/b%20c.png" alt=" A map "/></body>"""
        assertEquals("A map", altOf(html, "OPS/text/ch1.xhtml", "OPS/img/b%20c.png"))
        assertNull(altOf(html, "OPS/text/ch1.xhtml", "OPS/img/d.png"))
    }

    @Test fun `the picture of an svg cover is found from the page`() {
        val svg = """<svg xmlns:xlink="http://www.w3.org/1999/xlink"><image xlink:href="../img/cover.jpg"/></svg>"""
        assertEquals("OPS/img/cover.jpg", svgImage(svg, "OPS/text/cover.xhtml"))
        assertNull(svgImage("""<svg><image href="https://elsewhere/x.jpg"/></svg>""", "OPS/a.xhtml"))
    }
}
