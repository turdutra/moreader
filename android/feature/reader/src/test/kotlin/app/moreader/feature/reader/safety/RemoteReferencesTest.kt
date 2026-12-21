package app.moreader.feature.reader.safety

import app.moreader.feature.reader.safety.MarkupSanitizer.Kind
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class RemoteReferencesTest {
    private fun xhtml(body: String, head: String = "") =
        """<?xml version="1.0" encoding="UTF-8"?><html xmlns="http://www.w3.org/1999/xhtml"><head><title>t</title>$head</head><body>$body</body></html>"""

    private fun clean(body: String, head: String = "") =
        MarkupSanitizer.sanitize(xhtml(body, head), Kind.Xml, blockRemote = true)

    @Test fun `what is remote`() {
        for (remote in listOf(
            "http://x.example/a.png",
            "HTTPS://x.example",
            " https://x.example",
            "//x.example/a.png",
            "ftp://x/y",
            "file:///etc/passwd",
            "content://x",
            "ht\ttps://x.example",
        )) {
            assertTrue(remote, RemoteReferences.isRemote(remote))
        }
        for (local in listOf(
            "a.png",
            "../img/a.png",
            "/OEBPS/a.png",
            "#frag",
            "ch2.xhtml#x",
            "data:image/png;base64,AAAA",
            "",
        )) {
            assertFalse(local, RemoteReferences.isRemote(local))
        }
    }

    @Test fun `remote images, media, styles and posters are removed, local ones stay`() {
        val out =
            clean(
                """<img src="https://tracker.example/p.gif" alt="a"/><img src="pic.png" alt="b"/><video poster="http://x/p.jpg" src="//x/v.mp4"/>
                   <audio src="https://x/a.mp3"/><img srcset="a.png 1x, https://x/b.png 2x" alt="c"/><img srcset="a.png 1x, a2.png 2x" alt="d"/>
                   <img src="data:image/gif;base64,R0lGODlhAQABAAAAACw=" alt="e"/>""",
                head = """<link rel="stylesheet" href="https://x/style.css"/><link rel="stylesheet" href="style.css"/>""",
            ).lowercase()
        assertFalse("tracker.example" in out)
        assertFalse("http://x" in out || "https://x" in out || "//x/" in out)
        assertTrue("""src="pic.png"""" in out)
        assertTrue("""srcset="a.png 1x, a2.png 2x"""" in out)
        assertTrue("data:image/gif" in out)
        assertTrue("""href="style.css"""" in out)
    }

    @Test fun `links to the web stay, the reader decides whether to follow them`() {
        val out = clean("""<a href="https://example.org/page">web</a><a href="ch2.xhtml">local</a>""")
        assertTrue("""href="https://example.org/page"""" in out)
        assertTrue("""href="ch2.xhtml"""" in out)
        assertFalse("ping" in clean("""<a href="x.xhtml" ping="https://tracker.example/p">x</a>"""))
    }

    @Test fun `style sheets lose imports and remote urls, keep the rest`() {
        val css =
            """@import url("https://x/a.css"); @import 'b.css'; @charset "utf-8";
               p { color: red; background: url(https://x/bg.png) } div { background: url( 'img/ok.png' ) }
               @font-face { font-family: F; src: url(//x/f.woff2), url(fonts/f.woff2) }
               i { background: url(\68ttp://x/y.png); border-image: image-set("https://x/z.png" 1x); content: url(data:image/gif;base64,AAAA) }"""
        val out = RemoteReferences.scrubCss(css)
        assertFalse(out, "@import" in out)
        assertFalse(out, "url(https" in out || "url(//" in out || "url(\\" in out)
        // image-set() names its URL as a string: the function is made unknown, so the declaration is dropped
        assertFalse(out, "image-set(" in out)
        assertTrue(out, """moreader-removed("https://x/z.png" 1x)""" in out)
        assertTrue(out, "color: red" in out)
        assertTrue(out, "url( 'img/ok.png' )" in out)
        assertTrue(out, "url(fonts/f.woff2)" in out)
        assertTrue(out, "url(data:image/gif;base64,AAAA)" in out)
        assertEquals("a { b: c }", RemoteReferences.scrubCss("a { b: c }"))
    }

    @Test fun `style elements and attributes are scrubbed too`() {
        val out =
            clean(
                """<p style="background:url(https://x/a.png);color:red">t</p>""",
                head =
                    """<style type="text/css">@import url(https://x/a.css); """ +
                        """p { background: url(https://x/b.png); color: blue }</style>""",
            )
        assertFalse(out, "https://x" in out || "@import" in out)
        assertTrue(out, "color:red" in out && "color: blue" in out)
    }

    @Test fun `a standalone svg loses its remote images and styles`() {
        val svg =
            """<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="10" height="10">
                 <style>@import url(https://x/a.css); .a { fill: url(https://x/p.svg#g) }</style>
                 <image href="https://x/a.png" width="1" height="1"/><image xlink:href="//x/b.png"/><image href="cover.png"/>
                 <rect style="fill:url(https://x/g)" width="1" height="1"/><a href="https://example.org/">link</a>
               </svg>"""
        val out = MarkupSanitizer.sanitize(svg, Kind.Xml, csp = "default-src 'none'", blockRemote = true)
        assertFalse(out, "https://x" in out || "//x/" in out || "@import" in out)
        assertTrue(out, """href="cover.png"""" in out)
        assertTrue("an svg has no head: no policy meta", "Content-Security-Policy" !in out)
        assertTrue("links stay", "https://example.org/" in out)
    }

    @Test fun `without the option nothing changes`() {
        val out = MarkupSanitizer.sanitize(xhtml("""<img src="https://x/a.png"/>"""), Kind.Xml)
        assertTrue("https://x/a.png" in out)
    }

    @Test fun `html pages are handled by the html parser too`() {
        val out = MarkupSanitizer.sanitize(
            """<html><head><style>p{background:url(http://x/a.png)}</style></head><body><img src="http://x/b.png"></body></html>""",
            Kind.Html,
            blockRemote = true,
        )
        assertFalse(out, "http://x" in out)
    }
}
