package app.moreader.feature.reader.web

import android.annotation.SuppressLint
import android.content.Context
import android.net.Uri
import android.webkit.WebSettings
import android.webkit.WebView
import androidx.webkit.WebMessageCompat
import androidx.webkit.WebViewAssetLoader
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import java.io.File
import java.util.UUID

/**
 * Builds the WebView of the MOBI/AZW3/FB2 reader and locks it down (ADR 0013). JavaScript is on
 * because foliate-js is JavaScript, but only our own page runs it: the page, foliate-js and the
 * book are the only things the WebView can load (see [BookRequestPolicy]), they come from the APK
 * and the app's cache through [WebViewAssetLoader], and the network, files, content providers and
 * cookies are not reachable from it.
 */
internal object ReaderWebView {
    const val PAGE_URL = "${BookRequestPolicy.ORIGIN}${BookRequestPolicy.READER_PREFIX}index.html"

    /** The name of the object the page posts its messages to (`window.moreaderHost`). */
    const val HOST_OBJECT = "moreaderHost"

    class Session(
        val webView: WebView,
        /** The path of the book file on the page's origin. */
        val bookPath: String,
        val messagesSupported: Boolean,
    )

    @SuppressLint("SetJavaScriptEnabled")
    fun create(
        context: Context,
        bookFile: File,
        mimeType: String,
        background: Int,
        onEvent: (FoliateEvent) -> Unit,
        onExternalLink: (String) -> Unit,
    ): Session {
        val extension = bookFile.extension.lowercase().ifEmpty { "bin" }
        val bookName = "${UUID.randomUUID()}.$extension"
        val loader =
            WebViewAssetLoader
                .Builder()
                .setDomain(BookRequestPolicy.HOST)
                .addPathHandler(BookRequestPolicy.READER_PREFIX, ReaderAssetHandler(context, "reader"))
                .addPathHandler(BookRequestPolicy.FOLIATE_PREFIX, ReaderAssetHandler(context, "foliate"))
                .addPathHandler(BookRequestPolicy.BOOK_PREFIX, BookFileHandler(bookName, bookFile, mimeType))
                .build()

        val webView = WebView(context)
        lockDown(webView.settings)
        webView.setBackgroundColor(background)
        webView.isHapticFeedbackEnabled = false
        webView.webViewClient =
            ReaderWebViewClient(loader, onExternalLink) {
                onEvent(FoliateEvent.Failed("The reader's web view crashed. Close the book and open it again."))
            }
        // Nothing else a page could ask for: no window.open, no permissions, no file chooser.
        webView.webChromeClient = android.webkit.WebChromeClient()

        val supported = WebViewFeature.isFeatureSupported(WebViewFeature.WEB_MESSAGE_LISTENER)
        if (WebViewFeature.isFeatureSupported(WebViewFeature.WEB_MESSAGE_LISTENER)) {
            WebViewCompat.addWebMessageListener(
                webView,
                HOST_OBJECT,
                setOf(BookRequestPolicy.ORIGIN),
            ) { _, message: WebMessageCompat, sourceOrigin: Uri, isMainFrame: Boolean, _ ->
                // Chapters are `blob:` frames of the same origin and would also see this object: only
                // the page itself (the main frame) is trusted to talk to the app.
                if (isMainFrame && sourceOrigin.toString() == BookRequestPolicy.ORIGIN) {
                    FoliateMessages.parse(message.data)?.let(onEvent)
                }
            }
        }
        return Session(webView, "${BookRequestPolicy.BOOK_PREFIX}$bookName", supported)
    }

    /** The WebView settings of the reader; a test pins every one of them. */
    @SuppressLint("SetJavaScriptEnabled")
    fun lockDown(settings: WebSettings) {
        settings.javaScriptEnabled = true
        settings.allowFileAccess = false
        settings.allowContentAccess = false
        @Suppress("DEPRECATION")
        settings.allowFileAccessFromFileURLs = false
        @Suppress("DEPRECATION")
        settings.allowUniversalAccessFromFileURLs = false
        settings.domStorageEnabled = false
        @Suppress("DEPRECATION")
        settings.databaseEnabled = false
        settings.blockNetworkLoads = true
        settings.mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
        settings.javaScriptCanOpenWindowsAutomatically = false
        settings.setSupportMultipleWindows(false)
        settings.setGeolocationEnabled(false)
        settings.mediaPlaybackRequiresUserGesture = true
        settings.safeBrowsingEnabled = false
        settings.cacheMode = WebSettings.LOAD_NO_CACHE
        settings.builtInZoomControls = false
        settings.setSupportZoom(false)
        settings.textZoom = 100
    }
}
