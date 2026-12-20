package app.moreader.feature.reader.web

import android.view.ViewGroup
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalLifecycleOwner
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import app.moreader.feature.reader.BookFormat
import app.moreader.feature.reader.ReaderCommands
import app.moreader.feature.reader.ReaderError
import app.moreader.feature.reader.ReaderPalette
import app.moreader.feature.reader.ReaderSession
import app.moreader.feature.reader.foliateHint
import app.moreader.feature.reader.locator.BookPosition
import app.moreader.feature.reader.prefs.ReaderPrefs
import java.io.File

/**
 * The reader for MOBI, AZW3 and FB2: foliate-js in a locked-down WebView (see [ReaderWebView]). The
 * page tells us about the book and the position; we tell it what to do with `evaluateJavascript`.
 */
@Composable
internal fun FoliateReaderHost(
    file: File,
    format: BookFormat,
    sourceName: String,
    start: BookPosition?,
    prefs: ReaderPrefs,
    session: ReaderSession,
    onPosition: (BookPosition) -> Unit,
    modifier: Modifier = Modifier,
) {
    val context = LocalContext.current
    val systemDark = isSystemInDarkTheme()
    val latestPrefs by rememberUpdatedState(prefs)
    val latestDark by rememberUpdatedState(systemDark)
    val latestOnPosition by rememberUpdatedState(onPosition)
    var opened by remember(file) { mutableStateOf(false) }
    val holder = remember(file) { arrayOfNulls<ReaderWebView.Session>(1) }
    val background = ReaderPalette.of(prefs.theme, systemDark).background

    fun run(js: String) {
        holder[0]?.webView?.evaluateJavascript(js, null)
    }

    val first = remember(file) { arrayOfNulls<BookPosition>(1) }

    AndroidView(
        modifier = modifier.fillMaxSize(),
        factory = {
            val created =
                ReaderWebView.create(
                    context = context,
                    bookFile = file,
                    mimeType = format.foliateHint(sourceName).mimeType,
                    background = background,
                    onEvent = { event ->
                        when (event) {
                            FoliateEvent.Ready -> {
                                run(
                                    FoliateCommands.open(
                                        holder[0]!!.bookPath,
                                        format.foliateHint(sourceName),
                                        start,
                                        latestPrefs,
                                        latestDark,
                                    ),
                                )
                            }

                            is FoliateEvent.Opened -> {
                                if (event.title.isNotBlank()) session.title = event.title
                                session.toc = event.toc
                                session.rtl = event.rtl
                                session.fixedLayout = event.fixedLayout
                                session.loading = false
                                opened = true
                            }

                            is FoliateEvent.Relocated -> {
                                session.fraction = event.totalProgression.toFloat()
                                session.chapter = event.title
                                val position =
                                    BookPosition(
                                        href = event.href,
                                        type = BookPosition.EPUB_TYPE,
                                        title = event.title,
                                        progression = event.progression,
                                        totalProgression = event.totalProgression,
                                        cfi = event.cfi,
                                    )
                                // The first position is where the book opened: nothing was read yet.
                                if (first[0] == null) {
                                    first[0] = position
                                } else if (position != first[0]) {
                                    latestOnPosition(position)
                                }
                            }

                            is FoliateEvent.Action -> {
                                session.handle(event.action)
                            }

                            is FoliateEvent.ExternalLink -> {
                                session.externalUrl = event.url
                            }

                            is FoliateEvent.Failed -> {
                                session.loading = false
                                session.error = ReaderError.Message(event.message)
                            }
                        }
                    },
                    onExternalLink = { session.externalUrl = it },
                )
            holder[0] = created
            created.webView.layoutParams = ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
            if (!created.messagesSupported) {
                session.loading = false
                session.error = ReaderError.WebViewTooOld
            } else {
                created.webView.loadUrl(ReaderWebView.PAGE_URL)
            }
            session.commands =
                object : ReaderCommands {
                    override fun next() = run(FoliateCommands.next())

                    override fun previous() = run(FoliateCommands.prev())

                    override fun goTo(entry: TocEntry) = run(FoliateCommands.goToHref(entry.href))

                    override fun goToFraction(fraction: Float) = run(FoliateCommands.goToFraction(fraction.toDouble()))

                    override fun goTo(position: BookPosition) = run(FoliateCommands.goToPosition(position))
                }
            created.webView
        },
        onRelease = { view ->
            session.commands = null
            holder[0] = null
            (view.parent as? ViewGroup)?.removeView(view)
            view.stopLoading()
            view.destroy()
        },
    )

    LaunchedEffect(prefs, systemDark, opened) {
        if (opened) run(FoliateCommands.apply(prefs, systemDark))
    }

    val lifecycle = LocalLifecycleOwner.current.lifecycle
    DisposableEffect(lifecycle) {
        val observer =
            LifecycleEventObserver { _, event ->
                when (event) {
                    Lifecycle.Event.ON_PAUSE -> holder[0]?.webView?.onPause()
                    Lifecycle.Event.ON_RESUME -> holder[0]?.webView?.onResume()
                    else -> Unit
                }
            }
        lifecycle.addObserver(observer)
        onDispose { lifecycle.removeObserver(observer) }
    }
}
