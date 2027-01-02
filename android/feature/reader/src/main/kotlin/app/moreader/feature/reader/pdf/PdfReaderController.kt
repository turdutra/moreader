package app.moreader.feature.reader.pdf

import android.os.RemoteException
import app.moreader.feature.reader.PageAction
import app.moreader.feature.reader.ReaderCommands
import app.moreader.feature.reader.ReaderSession
import app.moreader.feature.reader.locator.BookPosition
import app.moreader.feature.reader.marks.ReaderMark
import app.moreader.feature.reader.marks.ReaderSelection
import app.moreader.feature.reader.marks.SearchHit
import app.moreader.feature.reader.marks.SearchState
import app.moreader.feature.reader.tapAction
import app.moreader.feature.reader.web.TocEntry
import app.moreader.marks.mark
import app.moreader.marks.markDrawn
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonObject
import kotlin.math.abs
import kotlin.math.ceil

/** A rectangle drawn over a page, with its colour (ARGB). */
internal data class Painted(
    val page: Int,
    val box: PageBox,
    val color: Int,
)

/** What the controller asks of the view that draws the pages (`PdfView`; the tests have their own). Pages from 0. */
internal interface PdfScreen {
    fun scrollToPage(page: Int)

    /** Brings a place of a page into view. */
    fun scrollTo(
        page: Int,
        box: PageBox,
    )

    /** Draws these and nothing else. */
    fun paint(areas: List<Painted>)

    fun clearSelection()
}

/** A tap at a place of a page, in the page's points. */
internal data class PagePoint(
    val page: Int,
    val x: Float,
    val y: Float,
)

private const val SELECTION_SETTLES_MS = 150L

/** Translucent, over black words: the highlight colours of ADR 0020. */
private const val MARK_ALPHA = 0x66
private const val HIT_COLOR = 0x66ff9800
private const val SPOKEN_COLOR = 0x553f8cff

/**
 * The new PDF view's side of the reader's chrome: places, marks, selection, search and the spoken sentence, over a
 * [PdfPages] and a [PdfScreen]. It lives as long as the view; everything runs on the main thread.
 */
internal class PdfReaderController(
    private val screen: PdfScreen,
    private val pages: PdfPages,
    private val session: ReaderSession,
    private val scope: CoroutineScope,
    start: BookPosition?,
    private val onPosition: (BookPosition) -> Unit,
    /** "Page 3", for a search hit. */
    private val pageName: (page: Int) -> String,
    /** The process that parses the file died. */
    private val onDied: (Throwable) -> Unit,
) : ReaderCommands {
    private val count = pages.pageCount
    private val tracker = PlaceTracker(pageOf(start, count) ?: 0)
    private var shown: List<ShownPage> = emptyList()
    private var height = 0
    private var reported: BookPosition? = null

    /** The last thing that moved the pages was a finger, not a tap, a jump or the voice. */
    private var byFinger = false

    private var chapters: List<ChapterStart> = emptyList()
    private var marks: List<ReaderMark> = emptyList()
    private val placed = HashMap<String, Pair<Int, List<PageBox>>?>()
    private var marksJob: Job? = null
    private var hit: Pair<Int, List<PageBox>>? = null
    private var hitJob: Job? = null
    private var spoken: List<Painted> = emptyList()
    private var spokenJob: Job? = null
    private var searchJob: Job? = null
    private var selectionJob: Job? = null
    private val links = HashMap<Int, List<PageLink>>()

    /** The document is in the view. */
    fun loaded() {
        if (tracker.page > 0) screen.scrollToPage(tracker.page)
        session.loading = false
    }

    fun contents(
        toc: List<TocEntry>,
    ) {
        session.toc = toc
        chapters = flatten(toc).mapNotNull { entry -> pageOfLink(entry.href)?.let { ChapterStart(entry.label, it) } }.sortedBy { it.page }
        session.chapter = chapterAt(chapters, tracker.page)
    }

    private fun flatten(entries: List<TocEntry>): List<TocEntry> = entries.flatMap { listOf(it) + flatten(it.children) }

    /** The view shows other pages, or the same ones elsewhere. */
    fun viewport(
        visible: List<ShownPage>,
        viewHeight: Int,
    ) {
        shown = visible
        height = viewHeight
        val page = tracker.saw(visible, viewHeight) ?: return
        show(page)
        for (near in visible) {
            if (near.page !in links) {
                links[near.page] = emptyList()
                guarded { links[near.page] = pages.links(near.page) }
            }
        }
    }

    /** A finger moves the pages. */
    fun moved() {
        byFinger = true
        tracker.moved()
    }

    private fun show(page: Int) {
        val position = BookPosition.pdf(page + 1, count)
        session.position = position
        session.fraction = (position.totalProgression ?: 0.0).toFloat()
        session.pageLabel = "${page + 1} / $count"
        session.chapter = chapterAt(chapters, page)
        // The first one is where the book opened: nothing was read yet.
        val before = reported
        reported = position
        if (before != null && before != position) {
            // Scrolled to another page: read on, as by a tap. (A jump and the voice do not come by a finger.)
            if (byFinger) session.turned()
            onPosition(position)
            markDrawn { "book.at ${page + 1} page=${page + 1}" }
        }
        session.showedPage(page + 1, count)
    }

    private fun go(page: Int) {
        val target = page.coerceIn(0, maxOf(0, count - 1))
        byFinger = false
        tracker.goTo(target)
        screen.scrollToPage(target)
        // A page that is on screen already (the last ones of a book) may not move the view at all.
        if (shown.any { it.page == target }) tracker.saw(shown, height)?.let(::show)
    }

    override fun next() {
        mark { "book.turn" }
        if (tracker.page < count - 1) go(tracker.page + 1)
    }

    override fun previous() {
        if (tracker.page > 0) go(tracker.page - 1)
    }

    override fun goTo(entry: TocEntry) {
        pageOfLink(entry.href)?.let(::go)
    }

    override fun goToFraction(fraction: Float) = go(ceil(fraction.toDouble() * count).toInt() - 1)

    override fun goTo(position: BookPosition) {
        pageOf(position, count)?.let(::go)
    }

    /**
     * A tap at [x] of a view [width] wide, on [point] of a page (null: beside the pages). On a link of the book the view
     * goes there by itself; on a highlight its dialog opens; else the sides turn the page and the middle shows the bars.
     */
    fun tapped(
        x: Float,
        width: Float,
        point: PagePoint?,
    ) {
        // A tap while text is selected only drops the selection.
        if (session.selection != null) {
            clearSelection()
            return
        }
        if (point != null) {
            val link = links[point.page]?.firstOrNull { link -> link.boxes.any { it.contains(point.x, point.y) } }
            if (link?.url != null) return
            if (link?.page != null) {
                session.jump()
                byFinger = false
                tracker.moved()
                return
            }
            val mark =
                marks.lastOrNull { mark ->
                    val at = placed[key(mark)]
                    mark.highlight && at?.first == point.page && at.second.any { it.contains(point.x, point.y) }
                }
            if (mark != null) {
                session.tappedMark = mark.id
                return
            }
        }
        val action: PageAction = tapAction(x, width, false)
        session.handle(action)
    }

    /** Words were selected (null: nothing is any more); [boxes] are on [page]. */
    fun selected(
        page: Int,
        text: String,
        first: PageBox?,
        lowerHalf: Boolean,
    ) {
        selectionJob?.cancel()
        selectionJob =
            guarded {
                // The handles move: only what they come to rest on is looked for.
                delay(SELECTION_SETTLES_MS)
                val words = text.trim()
                if (words.isEmpty()) {
                    session.selection = null
                } else {
                    val locator = selectionLocator(pages, page, words, first)
                    session.selection = ReaderSelection(cleanText(words).trim(), locator, lowerHalf)
                }
            }
    }

    fun unselected() {
        selectionJob?.cancel()
        session.selection = null
    }

    override fun clearSelection() {
        screen.clearSelection()
        unselected()
    }

    private fun key(mark: ReaderMark) = "${mark.id} ${mark.locator}"

    override fun showMarks(marks: List<ReaderMark>) {
        this.marks = marks
        marksJob?.cancel()
        redraw()
        marksJob =
            guarded {
                // Those near the page on screen first: a book may have hundreds. Those of one page follow each other, so that
                // its words are fetched from the other process once.
                val missing =
                    marks
                        .filter { it.highlight && key(it) !in placed }
                        .map { it to (pageOf(it.position, count) ?: 0) }
                        .sortedWith(compareBy({ (_, page) -> abs(page - tracker.page) }, { (_, page) -> page }))
                val once = LastText(pages)
                var undrawn = false
                try {
                    missing.forEachIndexed { index, (mark, page) ->
                        placed[key(mark)] = rectsOfMark(once, mark)
                        undrawn = true
                        // All are handed to the view each time: only when a page that can be seen has its own.
                        if (missing.getOrNull(index + 1)?.second != page && shown.any { it.page == page }) {
                            redraw()
                            undrawn = false
                        }
                    }
                } finally {
                    if (undrawn && currentCoroutineContext().isActive) redraw()
                }
            }
    }

    override fun goToMark(mark: ReaderMark) {
        val page = pageOf(mark.position, count) ?: return
        go(page)
        if (!mark.highlight) return
        guarded {
            val at = placed[key(mark)] ?: rectsOfMark(pages, mark)
            at?.second?.firstOrNull()?.let { screen.scrollTo(at.first, it) }
        }
    }

    override fun search(query: String) {
        searchJob?.cancel()
        clearHit()
        val words = query.trim().take(SearchState.MAX_QUERY)
        if (words.length < SearchState.MIN_QUERY) {
            session.search = SearchState()
            return
        }
        searchJob = scope.launch { searchPdf(pages, words, pageName) { session.search = it } }
    }

    override fun clearSearch() {
        searchJob?.cancel()
        session.search = SearchState()
        clearHit()
    }

    private fun clearHit() {
        hitJob?.cancel()
        hit = null
        redraw()
    }

    override fun showHit(hit: SearchHit) {
        val at = BookPosition.fromJson(hit.target)
        val page = pageOf(at, count) ?: return
        go(page)
        hitJob?.cancel()
        this.hit = null
        hitJob =
            guarded {
                val found =
                    rectsOfMark(pages, ReaderMark(HIT, true, hit.target, app.moreader.feature.reader.marks.HighlightColor.Yellow, null))
                this.hit = found
                redraw()
                found?.second?.firstOrNull()?.let { screen.scrollTo(found.first, it) }
            }
    }

    override fun showSentence(sentence: JsonObject?) {
        spokenJob?.cancel()
        val spans = spansOf(sentence)
        if (spans.isEmpty()) {
            spoken = emptyList()
            redraw()
            return
        }
        spokenJob =
            guarded {
                spoken =
                    spans.flatMap { span ->
                        val text = pages.text(span.page)
                        rectsOf(pages, span.page, text, span.start until span.end).map { Painted(span.page, it, SPOKEN_COLOR) }
                    }
                redraw()
                // The pages turn by themselves, with the voice.
                val first = spoken.firstOrNull()
                if (first != null && first.page != tracker.page) {
                    go(first.page)
                    screen.scrollTo(first.page, first.box)
                }
            }
    }

    private fun redraw() {
        val marked =
            marks.filter { it.highlight }.flatMap { mark ->
                val at = placed[key(mark)] ?: return@flatMap emptyList()
                val color = (MARK_ALPHA shl 24) or mark.color.rgb
                at.second.map { Painted(at.first, it, color) }
            }
        val found = hit?.let { (page, boxes) -> boxes.map { Painted(page, it, HIT_COLOR) } }.orEmpty()
        screen.paint(marked + found + spoken)
    }

    /** Work on the document that must not end the app; the death of its process is said. */
    private fun guarded(block: suspend () -> Unit): Job =
        scope.launch {
            try {
                block()
            } catch (e: CancellationException) {
                throw e
            } catch (e: RemoteException) {
                onDied(e)
            } catch (_: Exception) {
                // A page the renderer cannot read: it has no words, no links, no marks.
            }
        }

    private companion object {
        const val HIT = "search-hit"
    }
}
