package app.moreader.feature.reader.web

import android.content.Context
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.webkit.WebViewAssetLoader
import app.moreader.feature.reader.OwnFont
import java.io.ByteArrayInputStream
import java.io.File
import java.io.FileInputStream
import java.io.IOException
import java.io.InputStream

/** Headers every answer of the loader carries. */
private val COMMON_HEADERS =
    mapOf(
        "X-Content-Type-Options" to "nosniff",
        "Cache-Control" to "no-store",
        "Cross-Origin-Resource-Policy" to "same-origin",
        "Referrer-Policy" to "no-referrer",
    )

/** What a request the policy blocks gets: an empty `403`, never anything from the network. */
internal fun blockedResponse(): WebResourceResponse =
    WebResourceResponse("text/plain", "utf-8", 403, "Blocked", COMMON_HEADERS, ByteArrayInputStream(ByteArray(0)))

private fun notFoundResponse(): WebResourceResponse =
    // i18n-ignore: the reason phrase of an HTTP answer to the page, not shown.
    WebResourceResponse("text/plain", "utf-8", 404, "Not found", COMMON_HEADERS, ByteArrayInputStream(ByteArray(0)))

/** The MIME type of the files the page is made of; anything else is not served at all. */
internal fun mimeOf(path: String): String? =
    when (path.substringAfterLast('.', "").lowercase()) {
        "html" -> "text/html"
        "js", "mjs" -> "text/javascript"
        "css" -> "text/css"
        else -> null
    }

/**
 * Serves a folder of the APK's assets (the page, or the copied foliate-js) under one prefix. Only
 * `.html`, `.js` and `.css` files go out, with `nosniff`, and the page gets the Content-Security-Policy
 * as a header. A path with `..` or a backslash is refused.
 */
internal class ReaderAssetHandler(
    private val context: Context,
    private val assetDir: String,
) : WebViewAssetLoader.PathHandler {
    override fun handle(path: String): WebResourceResponse? {
        if (path.isEmpty() || path.split('/').any { it == ".." || it == "." || it.isEmpty() } || '\\' in path) return null
        val mime = mimeOf(path) ?: return null
        val stream =
            try {
                context.assets.open("$assetDir/$path")
            } catch (_: IOException) {
                return notFoundResponse()
            }
        val headers = if (mime ==
            "text/html"
        ) {
            COMMON_HEADERS + ("Content-Security-Policy" to BookRequestPolicy.PAGE_CSP)
        } else {
            COMMON_HEADERS
        }
        return WebResourceResponse(mime, "utf-8", 200, "OK", headers, stream)
    }
}

/**
 * Serves the one book file of this reader session at `/book/<name>`, and nothing else: not the
 * folder, not another file, whatever the page asks for. The file was downloaded by the app's own HTTP
 * client; this is how the bytes get to foliate-js without a JavaScript bridge carrying them.
 */
internal class BookFileHandler(
    private val name: String,
    private val file: File,
    private val mimeType: String,
) : WebViewAssetLoader.PathHandler {
    override fun handle(path: String): WebResourceResponse? {
        if (path != name) return null
        val stream: InputStream =
            try {
                FileInputStream(file)
            } catch (_: IOException) {
                return notFoundResponse()
            }
        return WebResourceResponse(mimeType, null, 200, "OK", COMMON_HEADERS + ("Content-Length" to file.length().toString()), stream)
    }
}

/** Serves the user's own fonts at `/font/<id>.<ext>`: only those of [fonts], and only under their own names. */
internal class FontHandler(
    private val fonts: () -> List<OwnFont>,
) : WebViewAssetLoader.PathHandler {
    override fun handle(path: String): WebResourceResponse? {
        val font = fonts().firstOrNull { it.path == path && OwnFont.isSafe(it) } ?: return null
        val stream: InputStream =
            try {
                FileInputStream(font.file)
            } catch (_: IOException) {
                return notFoundResponse()
            }
        return WebResourceResponse(font.mimeType, null, 200, "OK", COMMON_HEADERS, stream)
    }
}

/**
 * The web view client of the foliate-js reader. Every request goes through [BookRequestPolicy]; what
 * is allowed is answered by the asset loader (never the network), the rest is blocked. Navigation
 * away from the page is refused, and a tapped web link is handed to [onExternalLink] (the user
 * confirms it before a browser opens).
 */
internal class ReaderWebViewClient(
    private val loader: WebViewAssetLoader,
    private val onExternalLink: (String) -> Unit,
    private val onRenderProcessGone: () -> Unit,
) : WebViewClient() {
    override fun shouldInterceptRequest(
        view: WebView,
        request: WebResourceRequest,
    ): WebResourceResponse? {
        if (BookRequestPolicy.decide(request.url.toString(), request.method) == BookRequestPolicy.Verdict.Block) return blockedResponse()
        return loader.shouldInterceptRequest(request.url) ?: notFoundResponse()
    }

    override fun shouldOverrideUrlLoading(
        view: WebView,
        request: WebResourceRequest,
    ): Boolean {
        val nav = BookRequestPolicy.navigation(request.url.toString())
        if (nav is BookRequestPolicy.Navigation.External) onExternalLink(nav.url)
        return true // never navigate: the reader is one page
    }

    override fun onRenderProcessGone(
        view: WebView,
        detail: android.webkit.RenderProcessGoneDetail,
    ): Boolean {
        onRenderProcessGone()
        return true
    }
}
