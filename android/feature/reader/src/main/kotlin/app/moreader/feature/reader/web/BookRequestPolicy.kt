package app.moreader.feature.reader.web

import java.net.URI
import java.net.URISyntaxException

/**
 * What the foliate-js WebView may load, decided in one function (ADR 0013). The WebView has no
 * network: every request goes through `shouldInterceptRequest`, and only the page's own files, its
 * script and style, and the one book file are answered. Everything else (any other host, `http`,
 * `file`, `content`, websockets...) gets an empty `403`, whatever asked for it (a book's `<img
 * src=https://tracker/..>`, a script that slipped through, a redirect).
 */
object BookRequestPolicy {
    /** The origin the page, its scripts and the book are served from (WebViewAssetLoader's default). */
    const val HOST = "appassets.androidplatform.net"
    const val ORIGIN = "https://$HOST"

    /** Our own files: the page and foliate-js (copied into the APK's assets), under these prefixes. */
    const val READER_PREFIX = "/reader/"
    const val FOLIATE_PREFIX = "/foliate/"

    /** The book file of the open session, `/book/<random>.<ext>`. */
    const val BOOK_PREFIX = "/book/"

    /** The user's own fonts, `/font/<id>.<ext>`. */
    const val FONT_PREFIX = "/font/"

    enum class Verdict {
        Allow,
        Block,
    }

    /**
     * [method] is the request's HTTP method. Only GET (and HEAD) reach the loader; a POST, even to
     * our own origin, is blocked.
     */
    fun decide(
        url: String,
        method: String = "GET",
    ): Verdict {
        if (!method.equals("GET", ignoreCase = true) && !method.equals("HEAD", ignoreCase = true)) return Verdict.Block
        val lower = url.trim().lowercase()
        // Inline documents have nowhere to send anything: `data:` (images, fonts) and `about:blank`.
        // `blob:` is only ever created by our own page from the book's bytes: its origin must be ours.
        if (lower == "about:blank" || lower.startsWith("data:")) return Verdict.Allow
        if (lower.startsWith("blob:")) return if (lower.startsWith("blob:$ORIGIN/")) Verdict.Allow else Verdict.Block
        val uri =
            try {
                URI(url.trim())
            } catch (_: URISyntaxException) {
                return Verdict.Block
            }
        if (uri.scheme != "https" || uri.userInfo != null) return Verdict.Block
        if (uri.host?.lowercase() != HOST || (uri.port != -1 && uri.port != 443)) return Verdict.Block
        val path = uri.path ?: return Verdict.Block
        // `uri.path` is decoded: a `%2e%2e` that tries to climb out of the folders is `..` here.
        if (path.split('/').any { it == ".." || it == "." } || '\\' in path || '\u0000' in path) return Verdict.Block
        return if (isOwnPath(path)) Verdict.Allow else Verdict.Block
    }

    /** True for a path the loader serves: the page, foliate-js, or the book. */
    fun isOwnPath(path: String): Boolean =
        path.startsWith(READER_PREFIX) || path.startsWith(FOLIATE_PREFIX) || path.startsWith(BOOK_PREFIX) ||
            path.startsWith(FONT_PREFIX)

    /** What a click on a link or a navigation of the main frame should do. */
    sealed interface Navigation {
        /** A web link: hand it to the browser (after the user taps it; never loaded in the reader). */
        data class External(
            val url: String,
        ) : Navigation

        /** Anything else: the reader never navigates away from its page. */
        data object Ignore : Navigation
    }

    fun navigation(url: String): Navigation {
        val uri =
            try {
                URI(url.trim())
            } catch (_: URISyntaxException) {
                return Navigation.Ignore
            }
        val scheme = uri.scheme?.lowercase()
        return if ((scheme == "http" || scheme == "https") && uri.host != null && uri.host.lowercase() != HOST) {
            Navigation.External(url.trim())
        } else {
            Navigation.Ignore
        }
    }

    /**
     * The `Content-Security-Policy` of the reader page, sent as a header (the WebView enforces it, and
     * the chapters, which are `blob:` frames of this origin, inherit it). `script-src 'self'` is the
     * point: no inline script, no `eval`, no `blob:` or `data:` script, no other host. Mirrors the
     * web client's policy (ADR 0009) and is tighter: `default-src 'none'`.
     */
    const val PAGE_CSP =
        "default-src 'none'; " +
            "script-src 'self'; " +
            "style-src 'self' 'unsafe-inline' blob:; " +
            "img-src 'self' blob: data:; " +
            "font-src 'self' blob: data:; " +
            "media-src blob:; " +
            "frame-src blob:; " +
            "connect-src 'self' blob:; " +
            "worker-src 'none'; " +
            "object-src 'none'; " +
            "base-uri 'none'; " +
            "form-action 'none'"
}
