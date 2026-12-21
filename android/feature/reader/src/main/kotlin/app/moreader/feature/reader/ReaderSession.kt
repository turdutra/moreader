package app.moreader.feature.reader

import androidx.annotation.StringRes
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import app.moreader.feature.reader.locator.BookPosition
import app.moreader.feature.reader.marks.ReaderMark
import app.moreader.feature.reader.marks.ReaderSelection
import app.moreader.feature.reader.marks.SearchHit
import app.moreader.feature.reader.marks.SearchState
import app.moreader.feature.reader.speech.SpeechEngine
import app.moreader.feature.reader.web.TocEntry
import kotlinx.serialization.json.JsonObject

/** What the screen can ask an engine to do. Each engine installs its implementation in [ReaderSession.commands]. */
internal interface ReaderCommands {
    fun next()

    fun previous()

    fun goTo(entry: TocEntry)

    /** 0 to 1 over the whole book. */
    fun goToFraction(fraction: Float)

    /** Jump to a saved position (another device's). */
    fun goTo(position: BookPosition)

    /** Draws these highlights, replacing what was drawn. */
    fun showMarks(marks: List<ReaderMark>) {}

    /** Jumps to a highlight or bookmark. */
    fun goToMark(mark: ReaderMark) {
        mark.position?.let(::goTo)
    }

    /** Drops the text selection on the page. */
    fun clearSelection() {}

    /** Looks for [query] in the whole book; the hits arrive in [ReaderSession.search]. */
    fun search(query: String) {}

    fun clearSearch() {}

    /** Jumps to a hit and marks it. */
    fun showHit(hit: SearchHit) {}

    /** Follows reading aloud: marks the sentence being spoken (null: nothing is). */
    fun showSentence(sentence: JsonObject?) {}
}

/** Why the book is not shown. */
internal sealed interface ReaderError {
    /** The engine's own words, when we have no sentence of ours for them (English). */
    data class Message(
        val text: String,
    ) : ReaderError

    /** A sentence of ours, worded in the app's language where it is shown. */
    data class Resource(
        @param:StringRes val id: Int,
        val args: List<Any> = emptyList(),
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
    var commands by mutableStateOf<ReaderCommands?>(null)

    /** Where the book is open now, ready to be stored (a bookmark) or to start reading aloud from. */
    var position by mutableStateOf<BookPosition?>(null)

    /** The text selected on the page, or null. */
    var selection by mutableStateOf<ReaderSelection?>(null)

    /** A highlight the user tapped, waiting for its dialog. */
    var tappedMark by mutableStateOf<String?>(null)
    var search by mutableStateOf(SearchState())

    /** The book's language (`en`, `pt-BR`), when it says. */
    var language by mutableStateOf<String?>(null)

    /** Reads this book aloud from where it is, when the engine can (not a PDF). */
    var speech by mutableStateOf<(suspend () -> SpeechEngine?)?>(null)

    /** The user is moving through the book themselves (not a layout change): ends a visit to a clipping. */
    var userTurn: () -> Unit = {}

    fun handle(action: PageAction) {
        if (action != PageAction.ToggleChrome) userTurn()
        when (action) {
            PageAction.Next -> if (rtl) commands?.previous() else commands?.next()
            PageAction.Previous -> if (rtl) commands?.next() else commands?.previous()
            PageAction.ToggleChrome -> chromeVisible = !chromeVisible
        }
    }
}
