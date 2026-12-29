package app.moreader.feature.reader.web

import android.graphics.Bitmap
import android.util.Log
import android.view.KeyEvent
import android.view.View
import android.webkit.CookieManager
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.core.view.allViews

/**
 * Whether the phone can make a web view at all: "Android System WebView" can be missing, turned off or in the middle of
 * its own update, and then making one throws. Asking for the cookie manager loads the same code without a view.
 */
internal fun webViewsWork(): Boolean =
    try {
        CookieManager.getInstance()
        true
    } catch (e: RuntimeException) {
        Log.w("moreader.reader", "No web view on this phone now", e)
        false
    }

/**
 * Says for every web view under [root] that the app copes with the end of the process that draws them, and tells [onGone].
 * Readium's page views leave that open, and Android then ends the whole app: with a big book, or while the app is in the
 * background, it takes that process away whenever memory is short.
 */
internal fun guardWebViews(
    root: View,
    onGone: () -> Unit,
) {
    for (view in root.allViews.filterIsInstance<WebView>()) {
        val client = view.webViewClient
        if (client !is GuardedWebViewClient) view.webViewClient = GuardedWebViewClient(client, onGone)
    }
}

/**
 * [inner] with an answer for [onRenderProcessGone]. The methods below are all that Readium's clients override (a test reads
 * them from the library, so a new version that uses another one is noticed).
 */
internal class GuardedWebViewClient(
    private val inner: WebViewClient,
    private val onGone: () -> Unit,
) : WebViewClient() {
    override fun onRenderProcessGone(
        view: WebView,
        detail: RenderProcessGoneDetail?,
    ): Boolean {
        onGone()
        return true
    }

    override fun shouldOverrideUrlLoading(
        view: WebView,
        request: WebResourceRequest,
    ): Boolean = inner.shouldOverrideUrlLoading(view, request)

    override fun shouldInterceptRequest(
        view: WebView,
        request: WebResourceRequest,
    ): WebResourceResponse? = inner.shouldInterceptRequest(view, request)

    override fun shouldOverrideKeyEvent(
        view: WebView,
        event: KeyEvent,
    ): Boolean = inner.shouldOverrideKeyEvent(view, event)

    override fun onPageStarted(
        view: WebView,
        url: String?,
        favicon: Bitmap?,
    ) = inner.onPageStarted(view, url, favicon)

    override fun onPageFinished(
        view: WebView,
        url: String?,
    ) = inner.onPageFinished(view, url)

    override fun onPageCommitVisible(
        view: WebView,
        url: String?,
    ) = inner.onPageCommitVisible(view, url)

    override fun onReceivedError(
        view: WebView,
        request: WebResourceRequest,
        error: WebResourceError,
    ) = inner.onReceivedError(view, request, error)

    override fun onReceivedHttpError(
        view: WebView,
        request: WebResourceRequest,
        errorResponse: WebResourceResponse,
    ) = inner.onReceivedHttpError(view, request, errorResponse)

    override fun onScaleChanged(
        view: WebView,
        oldScale: Float,
        newScale: Float,
    ) = inner.onScaleChanged(view, oldScale, newScale)
}
