package app.moreader.feature.reader.web

import app.moreader.feature.reader.web.BookRequestPolicy.Verdict.Allow
import app.moreader.feature.reader.web.BookRequestPolicy.Verdict.Block
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class BookRequestPolicyTest {
    private val o = BookRequestPolicy.ORIGIN

    @Test fun `the page, foliate-js and the book are allowed`() {
        assertEquals(Allow, BookRequestPolicy.decide("$o/reader/index.html"))
        assertEquals(Allow, BookRequestPolicy.decide("$o/reader/reader.js"))
        assertEquals(Allow, BookRequestPolicy.decide("$o/foliate/view.js"))
        assertEquals(Allow, BookRequestPolicy.decide("$o/foliate/vendor/zip.js"))
        assertEquals(Allow, BookRequestPolicy.decide("$o/book/6f1c.mobi"))
        assertEquals(Allow, BookRequestPolicy.decide("https://appassets.androidplatform.net:443/book/x.mobi"))
    }

    @Test fun `every other host is blocked`() {
        for (url in listOf(
            "https://evil.example/x.png",
            "http://evil.example/x.png",
            "https://appassets.androidplatform.net.evil.example/reader/index.html",
            "https://evil.example/https://appassets.androidplatform.net/reader/index.html",
            "https://user@appassets.androidplatform.net/reader/index.html",
            "https://appassets.androidplatform.net:8443/reader/index.html",
            "ws://appassets.androidplatform.net/reader/index.html",
            "wss://evil.example/socket",
            "ftp://evil.example/x",
            "file:///data/data/app.moreader/files/x",
            "content://app.moreader.provider/x",
            "intent://scan/#Intent;scheme=zxing;end",
            "javascript:alert(1)",
            "http://appassets.androidplatform.net/reader/index.html", // plain http to our own host
        )) {
            assertEquals(url, Block, BookRequestPolicy.decide(url))
        }
    }

    @Test fun `our own host outside the three folders is blocked`() {
        for (path in listOf("/", "/index.html", "/assets/x", "/readerx/index.html", "/data/x", "/book", "/reader")) {
            assertEquals(path, Block, BookRequestPolicy.decide("$o$path"))
        }
    }

    @Test fun `path tricks are blocked`() {
        for (path in listOf(
            "/reader/../book/x.mobi/../../secret",
            "/reader/%2e%2e/etc",
            "/reader/%2E%2E/%2e%2e/x",
            "/reader/./x.js",
            "/reader/a\\..\\b",
            "/foliate/..%2f..%2fx",
        )) {
            assertEquals(path, Block, BookRequestPolicy.decide("$o$path"))
        }
    }

    @Test fun `only reads are allowed`() {
        assertEquals(Allow, BookRequestPolicy.decide("$o/reader/index.html", "GET"))
        assertEquals(Allow, BookRequestPolicy.decide("$o/reader/index.html", "head"))
        assertEquals(Block, BookRequestPolicy.decide("$o/reader/index.html", "POST"))
        assertEquals(Block, BookRequestPolicy.decide("$o/book/x.mobi", "PUT"))
    }

    @Test fun `data urls and our own blob urls are allowed, other blobs are not`() {
        assertEquals(Allow, BookRequestPolicy.decide("data:image/png;base64,AAAA"))
        assertEquals(Allow, BookRequestPolicy.decide("about:blank"))
        assertEquals(Allow, BookRequestPolicy.decide("blob:$o/0d6f"))
        assertEquals(Block, BookRequestPolicy.decide("blob:https://evil.example/0d6f"))
    }

    @Test fun `garbage is blocked`() {
        for (url in listOf(
            "",
            "   ",
            "not a url",
            "https://",
            "https://[::1",
            "https://appassets.androidplatform.net/reader/ index.html",
        )) {
            assertEquals(url, Block, BookRequestPolicy.decide(url))
        }
    }

    @Test fun `a tapped web link goes to the browser, nothing else navigates`() {
        assertEquals(BookRequestPolicy.Navigation.External("https://example.org/a"), BookRequestPolicy.navigation("https://example.org/a"))
        assertEquals(BookRequestPolicy.Navigation.External("http://example.org/a"), BookRequestPolicy.navigation("http://example.org/a"))
        for (url in listOf(
            "javascript:alert(1)",
            "file:///x",
            "content://x",
            "intent://x#Intent;end",
            "$o/reader/index.html",
            "mailto:a@b.c",
            "tel:1",
            "",
        )) {
            assertEquals(url, BookRequestPolicy.Navigation.Ignore, BookRequestPolicy.navigation(url))
        }
    }

    @Test fun `the page policy keeps scripts to our own files`() {
        val csp = BookRequestPolicy.PAGE_CSP
        val directives = csp.split(';').map { it.trim() }.associate { it.substringBefore(' ') to it.substringAfter(' ', "") }
        assertEquals("'self'", directives["script-src"])
        assertEquals("'none'", directives["default-src"])
        assertEquals("'none'", directives["worker-src"])
        assertEquals("'none'", directives["object-src"])
        assertEquals("'none'", directives["base-uri"])
        assertEquals("'none'", directives["form-action"])
        for (name in listOf("script-src", "default-src", "worker-src")) {
            val v = directives[name]!!
            for (bad in listOf("unsafe-inline", "unsafe-eval", "blob:", "data:", "https:", "*", "http")) {
                assertTrue(
                    "$name allows $bad",
                    bad !in v,
                )
            }
        }
        // no directive may name a host: the only origins are 'self' and blob:/data:
        assertTrue("http" !in csp)
        assertEquals(true, directives["connect-src"]!!.split(' ').all { it == "'self'" || it == "blob:" })
    }

    @Test fun `the user's fonts are served from their own folder`() {
        assertEquals(BookRequestPolicy.Verdict.Allow, BookRequestPolicy.decide("${BookRequestPolicy.ORIGIN}/font/abc.ttf"))
        assertEquals(BookRequestPolicy.Verdict.Block, BookRequestPolicy.decide("https://elsewhere.example/font/abc.ttf"))
        assertTrue("font-src 'self'" in BookRequestPolicy.PAGE_CSP)
    }
}
