package app.moreader.feature.reader.locator

import app.moreader.feature.reader.TestFiles
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

private fun parse(text: String) = BookPosition.fromJson(Json.parseToJsonElement(text))

class BookPositionTest {
    @Test fun `percent is the total progression with two decimals`() {
        assertEquals(42.34, BookPosition("a", totalProgression = 0.4234).percent, 0.0)
        assertEquals(0.0, BookPosition("a").percent, 0.0)
        assertEquals(100.0, BookPosition("a", totalProgression = 7.0).percent, 0.0)
        assertEquals(0.0, BookPosition("a", totalProgression = Double.NaN).percent, 0.0)
    }

    @Test fun `rejects what is not a locator`() {
        for (bad in listOf("null", "5", "\"x\"", "[]", "{}", "{\"href\": 3}")) assertNull(bad, parse(bad))
        assertNull(BookPosition.fromJson(null))
    }

    @Test fun `keeps the known fields, clamps, and drops wrong types`() {
        val p =
            parse(
                """{"href":"c.xhtml","type":"text/html","locations":
                   {"progression":"a","totalProgression":0.3,"position":12,"fragments":["#x",4]},"extra":true}""",
            )
        assertEquals(BookPosition("c.xhtml", type = "text/html", totalProgression = 0.3, position = 12), p)
        assertEquals(1.0, parse("""{"href":"a","locations":{"progression":4}}""")?.progression)
        assertNull(parse("""{"href":"a","locations":{"position":0}}""")?.position)
    }

    @Test fun `an epub position is written like the web's epubLocator`() {
        val json =
            BookPosition(
                "OEBPS/ch2.xhtml",
                type = BookPosition.EPUB_TYPE,
                title = "Chapter 2",
                progression = 0.25,
                totalProgression = 0.4,
                position = 7,
            ).toJson()
        assertEquals(
            Json.parseToJsonElement(
                """{"href":"OEBPS/ch2.xhtml","type":"application/xhtml+xml","title":"Chapter 2",
                   "locations":{"totalProgression":0.4,"progression":0.25,"position":7}}""",
            ),
            json,
        )
    }

    @Test fun `leaves out what it does not know`() {
        val json = BookPosition("a.xhtml", totalProgression = 2.0).toJson()
        assertEquals(
            1.0,
            json["locations"]!!
                .jsonObject["totalProgression"]!!
                .jsonPrimitive.content
                .toDouble(),
            0.0,
        )
        assertNull(json["title"])
        assertNull(json["locations"]!!.jsonObject["progression"])
        assertNull(json["locations"]!!.jsonObject["cfi"])
    }

    @Test fun `a pdf position is written like the web's pdfLocator`() {
        val p = BookPosition.pdf(5, 10)
        assertEquals(TestFiles.locator("web-pdf"), p)
        assertEquals(50.0, p.percent, 0.0)
        // clamped into the book
        assertEquals(1, BookPosition.pdf(0, 10).position)
        assertEquals(10, BookPosition.pdf(99, 10).position)
        assertEquals(100.0, BookPosition.pdf(10, 10).percent, 0.0)
    }

    @Test fun `the page of a stored pdf locator is clamped into the book`() {
        assertEquals(10, BookPosition("pdf", position = 99).pdfPage(10))
        assertNull(BookPosition("pdf").pdfPage(10))
    }

    @Test fun `restore prefers the cfi only when the engine can use it`() {
        val web = TestFiles.locator("web-epub-cfi")
        assertEquals(RestoreTarget.Cfi("epubcfi(/6/4!/4/2)"), web.restoreTarget(useCfi = true))
        assertEquals(RestoreTarget.Chapter("OEBPS/ch2.xhtml", 0.25), web.restoreTarget(useCfi = false))
        assertEquals(RestoreTarget.Fraction(0.05), TestFiles.locator("web-epub-no-progression").restoreTarget(useCfi = true))
        assertNull(BookPosition("a").restoreTarget(useCfi = true))
    }

    @Test fun `a pdf locator only fits a pdf`() {
        assertEquals(true, TestFiles.locator("web-pdf").isFor(app.moreader.feature.reader.BookFormat.Pdf))
        assertEquals(false, TestFiles.locator("web-pdf").isFor(app.moreader.feature.reader.BookFormat.Epub))
        assertEquals(true, TestFiles.locator("web-mobi-section").isFor(app.moreader.feature.reader.BookFormat.Mobi))
    }

    @Test fun `every locator the web wrote parses and survives a round trip through json`() {
        for (name in listOf("web-epub-cfi", "web-epub-space-in-name", "web-epub-no-progression", "web-mobi-section", "web-pdf")) {
            val p = TestFiles.locator(name)
            assertNotNull(name, p)
            assertEquals(name, p, BookPosition.fromJson(p.toJson()))
        }
    }

    @Test fun `hrefs are compared decoded, without a leading slash or fragment`() {
        assertEquals("OEBPS/text/chapter 3.xhtml", normalizeHref("OEBPS/text/chapter%203.xhtml"))
        assertEquals("OEBPS/ch1.xhtml", normalizeHref("/OEBPS/ch1.xhtml#p3"))
        assertEquals("OEBPS/ch1.xhtml", normalizeHref("./OEBPS/ch1.xhtml?x=1"))
        assertEquals("a+b.xhtml", normalizeHref("a+b.xhtml"))
        assertEquals("100%.xhtml", normalizeHref("100%.xhtml"))
        assertEquals(true, sameChapter("OEBPS/text/chapter%203.xhtml", "OEBPS/text/chapter 3.xhtml"))
    }

    @Test fun `the constants match the web client`() {
        val web = TestFiles.repo.resolve("web/src/lib/reader/locator.ts").readText()
        assertEquals("application/xhtml+xml", Regex("""EPUB_TYPE = '([^']+)'""").find(web)!!.groupValues[1])
        assertEquals(BookPosition.EPUB_TYPE, Regex("""EPUB_TYPE = '([^']+)'""").find(web)!!.groupValues[1])
        assertEquals(BookPosition.PDF_TYPE, Regex("""PDF_TYPE = '([^']+)'""").find(web)!!.groupValues[1])
        assertEquals(true, web.contains("href: 'pdf'"))
        assertEquals(BookPosition.PDF_HREF, "pdf")
    }
}
