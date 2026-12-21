package app.moreader.feature.reader.web

import android.content.Context
import android.net.Uri
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import androidx.test.core.app.ApplicationProvider
import androidx.webkit.WebViewAssetLoader
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import java.io.File

@RunWith(RobolectricTestRunner::class)
class ReaderWebViewTest {
    @get:Rule val folder = TemporaryFolder()
    private val context: Context = ApplicationProvider.getApplicationContext()
    private val o = BookRequestPolicy.ORIGIN

    private lateinit var bookFile: File
    private val externalLinks = mutableListOf<String>()

    private fun client(): ReaderWebViewClient {
        bookFile = folder.newFile("book.mobi").apply { writeBytes(byteArrayOf(1, 2, 3, 4)) }
        val loader =
            WebViewAssetLoader
                .Builder()
                .setDomain(BookRequestPolicy.HOST)
                .addPathHandler(BookRequestPolicy.READER_PREFIX, ReaderAssetHandler(context, "reader"))
                .addPathHandler(BookRequestPolicy.FOLIATE_PREFIX, ReaderAssetHandler(context, "foliate"))
                .addPathHandler(BookRequestPolicy.BOOK_PREFIX, BookFileHandler("abc.mobi", bookFile, "application/x-mobipocket-ebook"))
                .build()
        return ReaderWebViewClient(loader, { externalLinks += it }, {})
    }

    private fun request(
        url: String,
        method: String = "GET",
    ) = object : WebResourceRequest {
        override fun getUrl(): Uri = Uri.parse(url)

        override fun isForMainFrame() = false

        override fun isRedirect() = false

        override fun hasGesture() = true

        override fun getMethod() = method

        override fun getRequestHeaders(): Map<String, String> = emptyMap()
    }

    private fun WebResourceResponse.text() = data.readBytes().toString(Charsets.UTF_8)

    private fun WebView.fetch(
        c: ReaderWebViewClient,
        url: String,
        method: String = "GET",
    ) = c.shouldInterceptRequest(this, request(url, method))!!

    @Test fun `the page is served with the content security policy and scripts from our files only`() {
        val c = client()
        val webView = WebView(context)
        val page = webView.fetch(c, "$o/reader/index.html")
        assertEquals(200, page.statusCode)
        assertEquals("text/html", page.mimeType)
        assertEquals(BookRequestPolicy.PAGE_CSP, page.responseHeaders["Content-Security-Policy"])
        assertEquals("nosniff", page.responseHeaders["X-Content-Type-Options"])
        val html = page.text()
        assertTrue(html.contains("<script type=\"module\" src=\"reader.js\">"))
        // no inline script in the page: the CSP has no 'unsafe-inline' for scripts
        assertFalse(Regex("<script(?![^>]*\\ssrc=)[^>]*>").containsMatchIn(html))
        assertFalse("onclick" in html.lowercase())
    }

    @Test fun `the page's scripts and foliate-js are served from the apk as javascript`() {
        val c = client()
        val webView = WebView(context)
        for (path in listOf(
            "/reader/reader.js",
            "/reader/sanitize.js",
            "/reader/marks.js",
            "/foliate/search.js",
            "/foliate/tts.js",
            "/foliate/view.js",
            "/foliate/epub.js",
            "/foliate/mobi.js",
            "/foliate/fb2.js",
            "/foliate/vendor/zip.js",
            "/foliate/vendor/fflate.js",
        )) {
            val r = webView.fetch(c, "$o$path")
            assertEquals(path, 200, r.statusCode)
            assertEquals(path, "text/javascript", r.mimeType)
            assertTrue(path, r.data.readBytes().isNotEmpty())
        }
    }

    @Test fun `every module the page imports is in the apk`() {
        // static `import ... from './x.js'` in our page and in the copied foliate-js files
        val import = Regex("""^\s*(?:import|export)\s+(?:[^'"]*?from\s+)?['"](\.{1,2}/[^'"]+)['"]""", RegexOption.MULTILINE)

        fun check(
            dir: String,
            name: String,
        ) {
            val text = context.assets
                .open("$dir/$name")
                .bufferedReader()
                .readText()
            for (m in import.findAll(text)) {
                val target = File(
                    "$dir/$name",
                ).parentFile!!.resolve(m.groupValues[1]).normalize().path.removePrefix(File(".").normalize().path)
                try {
                    context.assets.open(target.trimStart('/')).close()
                } catch (e: java.io.IOException) {
                    throw AssertionError("$dir/$name imports ${m.groupValues[1]}, which is not in the assets ($target)", e)
                }
            }
        }
        check("reader", "reader.js")
        check("reader", "sanitize.js")
        check("reader", "marks.js")
        for (name in listOf(
            "view.js",
            "epub.js",
            "epubcfi.js",
            "paginator.js",
            "fixed-layout.js",
            "overlayer.js",
            "progress.js",
            "text-walker.js",
            "search.js",
            "tts.js",
            "mobi.js",
            "fb2.js",
        )) {
            check("foliate", name)
        }
    }

    @Test fun `the book is served at its own path and nothing else is`() {
        val c = client()
        val webView = WebView(context)
        val book = webView.fetch(c, "$o/book/abc.mobi")
        assertEquals(200, book.statusCode)
        assertEquals("application/x-mobipocket-ebook", book.mimeType)
        assertEquals(listOf<Byte>(1, 2, 3, 4), book.data.readBytes().toList())
        assertEquals(404, webView.fetch(c, "$o/book/other.mobi").statusCode)
        assertEquals(404, webView.fetch(c, "$o/book/").statusCode)
        assertEquals(404, webView.fetch(c, "$o/reader/missing.js").statusCode)
    }

    @Test fun `only html, js and css files go out of the asset folders`() {
        val c = client()
        val webView = WebView(context)
        // foliate's LICENSE and COMMIT are in the assets but are not web files
        assertEquals(404, webView.fetch(c, "$o/foliate/LICENSE").statusCode)
        assertEquals(404, webView.fetch(c, "$o/foliate/COMMIT").statusCode)
        assertEquals(403, webView.fetch(c, "$o/reader/../foliate/view.js").statusCode) // the policy refuses path tricks
    }

    @Test fun `everything else is blocked without touching the network`() {
        val c = client()
        val webView = WebView(context)
        for (url in listOf(
            "https://evil.example/x.png",
            "http://evil.example/x.png",
            "https://tracker.example/pixel.gif?ref=book",
            "file:///data/data/app.moreader/databases/x.db",
            "content://app.moreader.provider/x",
            "https://appassets.androidplatform.net/data/secret",
            "$o/reader/%2e%2e/%2e%2e/secret",
        )) {
            val r = webView.fetch(c, url)
            assertEquals(url, 403, r.statusCode)
            assertEquals(url, 0, r.data.readBytes().size)
        }
        assertEquals(403, webView.fetch(c, "$o/reader/index.html", method = "POST").statusCode)
    }

    @Test fun `a tapped web link is offered to the user and the page never navigates`() {
        val c = client()
        val webView = WebView(context)
        assertTrue(c.shouldOverrideUrlLoading(webView, request("https://example.org/page")))
        assertTrue(c.shouldOverrideUrlLoading(webView, request("javascript:alert(1)")))
        assertTrue(c.shouldOverrideUrlLoading(webView, request("file:///etc/passwd")))
        assertEquals(listOf("https://example.org/page"), externalLinks)
    }

    @Test fun `the web view is locked down`() {
        val s = WebView(context).settings
        ReaderWebView.lockDown(s)
        assertTrue(s.javaScriptEnabled) // our page only: foliate-js is JavaScript
        assertFalse(s.allowFileAccess)
        assertFalse(s.allowContentAccess)
        assertFalse(s.domStorageEnabled)
        assertFalse(s.javaScriptCanOpenWindowsAutomatically)
        assertFalse(s.supportMultipleWindows())
        assertTrue(s.blockNetworkLoads)
        assertEquals(android.webkit.WebSettings.MIXED_CONTENT_NEVER_ALLOW, s.mixedContentMode)
        @Suppress("DEPRECATION")
        assertFalse(s.allowFileAccessFromFileURLs)
        @Suppress("DEPRECATION")
        assertFalse(s.allowUniversalAccessFromFileURLs)
        assertEquals(android.webkit.WebSettings.LOAD_NO_CACHE, s.cacheMode)
    }
}
