package app.moreader.feature.reader.safety

import app.moreader.feature.reader.safety.MarkupSanitizer.Kind
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class MarkupSanitizerTest {
    private fun xhtml(body: String, head: String = "") =
        """<?xml version="1.0" encoding="UTF-8"?><html xmlns="http://www.w3.org/1999/xhtml"><head><title>t</title>$head</head><body>$body</body></html>"""

    private fun clean(
        body: String,
        head: String = "",
    ) = MarkupSanitizer.sanitize(xhtml(body, head), Kind.Xml).lowercase()

    @Test fun `scripts are removed with everything in them`() {
        val out = clean("""<p>hello</p><script>alert(1)</script><SCRIPT src="x.js"></SCRIPT><p>world</p>""")
        assertFalse("script" in out)
        assertFalse("alert" in out)
        assertTrue("hello" in out && "world" in out)
    }

    @Test fun `event handlers and script urls go, the element stays`() {
        val out =
            clean(
                """<p onclick="steal()" ONMOUSEOVER="x()">a</p><a href="javascript:alert(1)">b</a>
                   <a href=" JaVaScRiPt:alert(2)">c</a><a href="java&#9;script:alert(3)">d</a>
                   <img src="vbscript:x" alt="e"/><a href="ch2.xhtml#x">f</a>""",
            )
        assertFalse("onclick" in out || "onmouseover" in out || "javascript" in out || "vbscript" in out)
        assertTrue(Regex("<a>b</a>").containsMatchIn(out))
        assertTrue("""href="ch2.xhtml#x"""" in out)
        assertTrue("alt=\"e\"" in out)
    }

    @Test fun `elements that embed other documents or submit data are removed`() {
        for (tag in listOf("iframe", "frame", "embed", "object", "applet", "base", "form")) {
            val out = clean("""<p>keep</p><$tag src="https://evil.example/"><span>inner</span></$tag>""")
            assertFalse("$tag stayed: $out", "<$tag" in out)
            assertTrue("keep" in out)
        }
        assertFalse("<form" in clean("""<form action="https://evil.example"><input name="q"/></form>"""))
        assertFalse("formaction" in clean("""<p formaction="https://evil.example">x</p>"""))
        assertFalse("srcdoc" in clean("""<p srcdoc="&lt;script&gt;">x</p>"""))
    }

    @Test fun `head elements that fetch or navigate are removed`() {
        val out =
            clean(
                "<p>x</p>",
                """<meta http-equiv="refresh" content="0;url=https://evil.example"/><link rel="preload" href="https://evil.example/x"/>
                   <link rel="stylesheet preconnect" href="https://evil.example"/><link rel="stylesheet" href="style.css"/>
                   <meta name="viewport" content="width=device-width"/>""",
            )
        assertFalse("refresh" in out || "preload" in out || "preconnect" in out)
        assertTrue("""href="style.css"""" in out)
        assertTrue("viewport" in out)
    }

    @Test fun `svg tricks are removed`() {
        val out =
            clean(
                """<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink">
                   <foreignObject><div>html</div></foreignObject>
                   <use href="https://evil.example/x.svg#a"/><use xlink:href="data:image/svg+xml,x"/><use href="#ok"/>
                   <animate attributeName="href" to="javascript:alert(1)"/><set attributeName="onclick" to="x()"/>
                   <animate attributeName="opacity" from="0" to="1"/><svg:script xmlns:svg="http://www.w3.org/2000/svg">alert(1)</svg:script>
                   </svg>""",
            )
        assertFalse("foreignobject" in out || "evil.example" in out || "data:image" in out || "javascript" in out || "onclick" in out)
        assertFalse("alert" in out)
        assertTrue("""href="#ok"""" in out)
        assertTrue("opacity" in out)
    }

    @Test fun `ordinary content survives, entities and unicode too`() {
        val out = MarkupSanitizer.sanitize(
            xhtml("<h1>Título</h1><p>a&#160;b &amp; c — “quoted”</p><img src=\"cover.jpg\" alt=\"Cover\"/><div/>"),
            Kind.Xml,
        )
        assertTrue(out, "Título" in out)
        assertTrue(out, "a&#xa0;b &amp; c — “quoted”" in out)
        assertTrue(out, """<img src="cover.jpg" alt="Cover" />""" in out)
        assertTrue(out, out.startsWith("<?xml"))
        assertTrue(out, "xmlns=\"http://www.w3.org/1999/xhtml\"" in out)
    }

    @Test fun `html pages are cleaned as html`() {
        val out =
            MarkupSanitizer.sanitize(
                """<!DOCTYPE html><html><head><script>x()</script></head><body onload="x()"><p>keep<br>this</p><img src=x onerror=alert(1)></body></html>""",
                Kind.Html,
            )
        assertFalse("<script" in out || "onload" in out || "onerror" in out)
        assertTrue("keep<br>this" in out)
        assertTrue(out.startsWith("<!doctype html>", ignoreCase = true))
    }

    @Test fun `a policy meta is the first thing in the head`() {
        val csp = "script-src https://readium_assets"
        val out = MarkupSanitizer.sanitize(xhtml("<p>x</p>"), Kind.Xml, csp)
        val head = out.substringAfter("<head>")
        assertTrue(head, head.startsWith("""<meta http-equiv="Content-Security-Policy" content="$csp""""))
        // a page without a head gets one
        val noHead = MarkupSanitizer.sanitize("""<html xmlns="http://www.w3.org/1999/xhtml"><body><p>x</p></body></html>""", Kind.Xml, csp)
        assertTrue(noHead, noHead.contains("<head><meta http-equiv=\"Content-Security-Policy\""))
        assertTrue("</head>" in noHead)
        // and the html parser too
        assertTrue("Content-Security-Policy" in MarkupSanitizer.sanitize("<html><body>x</body></html>", Kind.Html, csp))
        // a standalone svg has no head to hold it
        assertFalse(
            "Content-Security-Policy" in
                MarkupSanitizer.sanitize(
                    """<svg xmlns="http://www.w3.org/2000/svg"><rect/></svg>""",
                    Kind.Xml,
                    csp,
                ),
        )
    }

    @Test fun `bytes in another encoding come out as utf-8 with the declaration fixed`() {
        val latin1 =
            """<?xml version="1.0" encoding="ISO-8859-1"?><html xmlns="http://www.w3.org/1999/xhtml">""" +
                """<head><title>t</title></head><body><p>café</p></body></html>"""
        val out = String(MarkupSanitizer.sanitizeBytes(latin1.toByteArray(Charsets.ISO_8859_1), Kind.Xml), Charsets.UTF_8)
        assertTrue(out, "café" in out)
        assertTrue(out, "UTF-8" in out && "ISO-8859-1" !in out)
    }

    @Test fun `what cannot be read is replaced, never passed on`() {
        val out = MarkupSanitizer.sanitize("", Kind.Xml)
        assertTrue(MarkupSanitizer.PLACEHOLDER_NOTE in out)
        // an empty html file is an empty page (the html parser always builds one): nothing to pass on
        val empty = String(MarkupSanitizer.sanitizeBytes(ByteArray(0), Kind.Html), Charsets.UTF_8)
        assertFalse("<script" in empty)
    }

    @Test fun `markup kinds`() {
        assertEquals(Kind.Xml, MarkupSanitizer.kindOfMediaType("application/xhtml+xml"))
        assertEquals(Kind.Xml, MarkupSanitizer.kindOfMediaType("image/svg+xml; charset=utf-8"))
        assertEquals(Kind.Html, MarkupSanitizer.kindOfMediaType("text/html"))
        assertEquals(null, MarkupSanitizer.kindOfMediaType("text/css"))
        assertEquals(null, MarkupSanitizer.kindOfMediaType(null))
        assertEquals(Kind.Xml, MarkupSanitizer.kindOfPath("OEBPS/text/chapter 3.xhtml"))
        assertEquals(Kind.Html, MarkupSanitizer.kindOfPath("a/b.HTML#frag"))
        assertEquals(Kind.Xml, MarkupSanitizer.kindOfPath("cover.svg"))
        assertEquals(null, MarkupSanitizer.kindOfPath("images/a.png"))
    }

    @Test fun `the prefix of a link is the book's to choose`() {
        val svg =
            """<svg xmlns="http://www.w3.org/2000/svg" xmlns:k="http://www.w3.org/1999/xlink">""" +
                """<a k:href="java&#10;script:alert(1)"><text>x</text></a><a k:href="ch2.xhtml"><text>y</text></a>""" +
                """<use href="#ok" k:href="https://x.example/a.svg#i"/><use k:href="#icon"/></svg>"""
        val clean = MarkupSanitizer.sanitize(svg, MarkupSanitizer.Kind.Xml)
        assertFalse(clean, "alert" in clean || "x.example" in clean)
        assertTrue(clean, "ch2.xhtml" in clean && "#icon" in clean)
    }

    @Test fun `every type a web view takes for a page of XML is one`() {
        assertEquals(MarkupSanitizer.Kind.Xml, MarkupSanitizer.kindOfMediaType("Application/Vnd.Odd+XML; x=y"))
        assertEquals(null, MarkupSanitizer.kindOfMediaType("image/png"))
    }
}
