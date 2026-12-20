package app.moreader.feature.reader

import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import app.moreader.feature.reader.locator.BookPosition
import app.moreader.feature.reader.web.TocEntry

/** What the screen can ask an engine to do. Each engine installs its implementation in [ReaderSession.commands]. */
internal interface ReaderCommands {
    fun next()

    fun previous()

    fun goTo(entry: TocEntry)

    /** 0 to 1 over the whole book. */
    fun goToFraction(fraction: Float)

    /** Jump to a saved position (another device's). */
    fun goTo(position: BookPosition)
}

/** Why the book is not shown. */
internal sealed interface ReaderError {
    /** The engine's own words ("This book is protected by DRM."). */
    data class Message(
        val text: String,
    ) : ReaderError

    /** The phone's Android System WebView cannot do what the MOBI/FB2 reader needs. */
    data object WebViewTooOld : ReaderError
}

/**
 * The state the reader chrome shows (title, contents, progress) and the handle to the engine behind
 * it. One per open book; the engine host fills it in, the screen reads it.
 */
@Stable
internal class ReaderSession(
    val format: BookFormat,
    initialTitle: String,
) {
    var title by mutableStateOf(initialTitle)
    var toc by mutableStateOf<List<TocEntry>>(emptyList())

    /** Position in the whole book, 0 to 1. */
    var fraction by mutableFloatStateOf(0f)
    var chapter by mutableStateOf<String?>(null)

    /** "Page 12 of 340" for a PDF. */
    var pageLabel by mutableStateOf<String?>(null)
    var rtl by mutableStateOf(false)
    var fixedLayout by mutableStateOf(false)

    /** True until the engine shows the first page. */
    var loading by mutableStateOf(true)

    /** A message when the book cannot be shown. */
    var error by mutableStateOf<ReaderError?>(null)
    var chromeVisible by mutableStateOf(true)

    /** A link in the book to a web page, waiting for the user to confirm. */
    var externalUrl by mutableStateOf<String?>(null)
    var commands: ReaderCommands? = null

    fun handle(action: PageAction) {
        when (action) {
            PageAction.Next -> if (rtl) commands?.previous() else commands?.next()
            PageAction.Previous -> if (rtl) commands?.next() else commands?.previous()
            PageAction.ToggleChrome -> chromeVisible = !chromeVisible
        }
    }
}
