package app.moreader.feature.reader

import android.os.SystemClock
import androidx.annotation.StringRes
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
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

    /**
     * Follows the audiobook: marks the sentence it speaks and, when [turn], keeps the words spoken at [now] on the
     * screen until cancelled (EPUB only).
     */
    suspend fun showVoice(
        sentence: VoiceSentence?,
        turn: Boolean,
        now: () -> Double,
    ) {}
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

/** The footnote or endnote behind a link that was tapped, shown over the page. */
internal data class BookNote(
    /** Its words, one line per paragraph. */
    val text: String,
    /** Goes to the note's own place in the book; null when the page does not show it. */
    val go: (() -> Unit)?,
)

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

    /** The engine can search the book: not the simple PDF view. */
    var searchable by mutableStateOf(format != BookFormat.Pdf)

    /** Position in the whole book, 0 to 1. */
    var fraction by mutableFloatStateOf(0f)
    var chapter by mutableStateOf<String?>(null)

    /** "Page 12 of 340" for a PDF. */
    var pageLabel by mutableStateOf<String?>(null)
    var rtl by mutableStateOf(false)
    var fixedLayout by mutableStateOf(false)

    /** True until the engine shows the first page. */
    var loading by mutableStateOf(true)

    /** The user went to a page (or the book was just opened) that is not on screen yet, as far as is known. */
    var pageAsked by mutableStateOf(true)

    /** Counts what [asked] was called for: whoever knows the page looks again whether it is there. */
    var asks by mutableIntStateOf(0)
        private set

    fun asked() {
        pageAsked = true
        asks++
    }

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

    /** How a place of one of its files is a place in the whole book, once the book is open (EPUB only). */
    var placeOf by mutableStateOf<((String, Double) -> BookPosition?)?>(null)

    /** Reads this book aloud from where it is, when the engine can (not the simple PDF view). */
    var speech by mutableStateOf<(suspend () -> SpeechEngine?)?>(null)

    /**
     * How often the page was built again because its web views were gone. It names the build on screen: [rendererGone]
     * hears from every web view of a build, and only the first word counts.
     */
    var build by mutableIntStateOf(0)
        private set

    /** The web views went again and again: nothing is built any more, and [error] says so. */
    var gaveUp by mutableStateOf(false)
        private set
    private val goneAt = ArrayDeque<Long>()

    /**
     * Android ended the process that draws the web views, to have its memory back (often while the app is not on
     * screen) or because it crashed. Such a web view shows nothing any more: the page is built again where it was.
     */
    fun rendererGone(
        build: Int,
        now: Long = SystemClock.elapsedRealtime(),
    ) {
        if (build != this.build || gaveUp) return
        goneAt.removeAll { now - it > GONE_WITHIN_MS }
        goneAt += now
        commands = null
        selection = null
        speech = null
        placeOf = null
        if (goneAt.size > MAX_REBUILDS) {
            gaveUp = true
            loading = false
            error = ReaderError.Resource(R.string.reader_error_crashed)
        } else {
            loading = true
            this.build++
        }
    }

    /** The user is moving through the book themselves (not a layout change): ends a visit to a clipping. */
    var userTurn: () -> Unit = {}

    var note by mutableStateOf<BookNote?>(null)

    /** What is on screen, once the engine has measured it. */
    var page by mutableStateOf<ReaderPage?>(null)
        private set
    private var pageTurned = false
    private var typicalShare: Double? = null

    /** The engine shows [key]: an ebook's screen. */
    fun showed(
        key: String,
        words: Int?,
        screen: Screen?,
        scrolled: Boolean,
    ) {
        if (screen?.full == true) typicalShare = screen.to - screen.from
        val left = screen?.left(typicalShare)
        val window = if (scrolled && screen != null) screen.from..screen.to else null
        showed(ReaderPage(key, words, window, chapterLeft = left?.first, bookLeft = left?.second))
    }

    /** The engine shows page [number] of [count] of a PDF. */
    fun showedPage(
        number: Int,
        count: Int,
    ) = showed(ReaderPage(number.toString(), words = null, bookLeft = (count - number).coerceAtLeast(0)))

    private fun showed(next: ReaderPage) {
        // A second look at the same page keeps how it was reached.
        val turned = if (next.key == page?.key) page?.turned == true else pageTurned.also { pageTurned = false }
        page = next.copy(turned = turned)
    }

    /** While visiting a clipping: where the user really is. */
    var visitedFrom: BookPosition? = null

    /**
     * Where the reader was before the last jump (contents, link, slider, search, highlight). A jump counts as reading
     * there, but the way back stays, also after turning pages, until it is taken or the book is closed.
     */
    var jumpedFrom by mutableStateOf<BookPosition?>(null)
        private set

    /** No page was turned since the jump: the reader may still be looking for the place. */
    var justJumped by mutableStateOf(false)
        private set

    /**
     * The user goes somewhere else in the book. Jumping again without reading there (another try with the slider) keeps
     * the first place: that is where they were.
     */
    fun jump() {
        val from = visitedFrom ?: jumpedFrom?.takeIf { justJumped } ?: position
        pageTurned = false
        userTurn()
        if (from == null) return
        jumpedFrom = from
        justJumped = true
    }

    /** The user turned the page: they read on where they are. */
    fun turned() {
        justJumped = false
        pageTurned = true
        userTurn()
    }

    /** "Back to where I was": the place, which is then used up. Going there is the user's own move, as the jump was. */
    fun wayBack(): BookPosition? =
        jumpedFrom?.also {
            jumpedFrom = null
            justJumped = false
            userTurn()
        }

    /** A tapped link inside the book: its note is shown, or (null) the reader goes there, which the caller does. */
    fun followed(note: BookNote?) {
        this.note = note
        if (note == null) jump()
    }

    fun handle(action: PageAction) {
        if (action != PageAction.ToggleChrome) turned()
        when (action) {
            PageAction.Next -> if (rtl) commands?.previous() else commands?.next()
            PageAction.Previous -> if (rtl) commands?.next() else commands?.previous()
            PageAction.ToggleChrome -> chromeVisible = !chromeVisible
        }
    }

    private companion object {
        /** More than this many times within [GONE_WITHIN_MS] is not memory: the page itself ends the process. */
        const val MAX_REBUILDS = 3
        const val GONE_WITHIN_MS = 60_000L
    }
}
