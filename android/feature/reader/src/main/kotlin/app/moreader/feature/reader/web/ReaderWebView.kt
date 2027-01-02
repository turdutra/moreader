package app.moreader.feature.reader.web

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Rect
import android.net.Uri
import android.view.ActionMode
import android.view.Menu
import android.view.MenuItem
import android.view.View
import android.webkit.WebSettings
import android.webkit.WebView
import androidx.webkit.WebMessageCompat
import androidx.webkit.WebViewAssetLoader
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import app.moreader.feature.reader.OwnFont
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
        /** The process that draws the page is gone: this web view shows nothing any more. */
        onGone: () -> Unit,
        ownFonts: () -> List<OwnFont> = { emptyList() },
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
                .addPathHandler(BookRequestPolicy.FONT_PREFIX, FontHandler(ownFonts))
                .build()

        val webView = SelectionWebView(context)
        lockDown(webView.settings)
        webView.setBackgroundColor(background)
        webView.isHapticFeedbackEnabled = false
        webView.webViewClient = ReaderWebViewClient(loader, onExternalLink, onGone)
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

/**
 * A WebView without Android's copy/share toolbar over a selection (the reader shows its own panel): the selection and
 * its handles stay, the action mode gets an empty menu.
 */
internal class SelectionWebView(
    context: Context,
) : WebView(context) {
    override fun startActionMode(callback: ActionMode.Callback?): ActionMode? = super.startActionMode(callback?.let(::EmptyMenu))

    override fun startActionMode(
        callback: ActionMode.Callback?,
        type: Int,
    ): ActionMode? = super.startActionMode(callback?.let(::EmptyMenu), type)

    /** Passes [inner] on (WebView needs it to keep its selection), but shows none of its items. */
    private class EmptyMenu(
        private val inner: ActionMode.Callback,
    ) : ActionMode.Callback2() {
        override fun onCreateActionMode(
            mode: ActionMode,
            menu: Menu,
        ): Boolean = inner.onCreateActionMode(mode, menu).also { menu.clear() }

        override fun onPrepareActionMode(
            mode: ActionMode,
            menu: Menu,
        ): Boolean {
            inner.onPrepareActionMode(mode, menu)
            menu.clear()
            return true
        }

        override fun onActionItemClicked(
            mode: ActionMode,
            item: MenuItem,
        ): Boolean = false

        override fun onDestroyActionMode(mode: ActionMode) = inner.onDestroyActionMode(mode)

        override fun onGetContentRect(
            mode: ActionMode,
            view: View,
            outRect: Rect,
        ) {
            if (inner is ActionMode.Callback2) inner.onGetContentRect(mode, view, outRect) else super.onGetContentRect(mode, view, outRect)
        }
    }
}
