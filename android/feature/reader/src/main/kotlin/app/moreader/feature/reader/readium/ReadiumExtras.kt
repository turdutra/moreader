@file:OptIn(ExperimentalReadiumApi::class)

package app.moreader.feature.reader.readium

import android.view.ActionMode
import android.view.Menu
import android.view.MenuItem
import app.moreader.feature.reader.ReaderCommands
import app.moreader.feature.reader.ReaderSession
import app.moreader.feature.reader.VoiceSentence
import app.moreader.feature.reader.locator.BookPosition
import app.moreader.feature.reader.locator.normalizeHref
import app.moreader.feature.reader.marks.ReaderMark
import app.moreader.feature.reader.marks.ReaderSelection
import app.moreader.feature.reader.marks.SearchHit
import app.moreader.feature.reader.marks.SearchState
import app.moreader.marks.mark
import app.moreader.marks.timed
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import org.json.JSONObject
import org.readium.r2.navigator.DecorableNavigator
import org.readium.r2.navigator.Decoration
import org.readium.r2.navigator.epub.EpubNavigatorFragment
import org.readium.r2.shared.ExperimentalReadiumApi
import org.readium.r2.shared.publication.Locator
import org.readium.r2.shared.publication.services.search.search
import org.readium.r2.shared.util.Try

private const val SELECTION_POLL_MS = 250L

/** Chromium may end and restart the selection mode while a handle is dragged: only a lasting end clears. */
private const val SELECTION_GONE_MS = 250L

/**
 * Replaces Android's selection toolbar (copy, share, ...) with the reader's own panel, and follows the selection
 * while its handles move. Readium has no "selection changed" event, so the selection is read back a few times a
 * second for as long as there is one.
 */
internal class ReadiumSelection(
    private val session: ReaderSession,
) : ActionMode.Callback {
    private var navigator: EpubNavigatorFragment? = null
    private var scope: CoroutineScope? = null
    private var poll: Job? = null
    private var gone: Job? = null

    fun attach(
        navigator: EpubNavigatorFragment,
        scope: CoroutineScope,
    ) {
        this.navigator = navigator
        this.scope = scope
    }

    override fun onCreateActionMode(
        mode: ActionMode,
        menu: Menu,
    ): Boolean {
        gone?.cancel()
        poll?.cancel()
        val navigator = navigator ?: return true
        poll =
            scope?.launch {
                while (isActive) {
                    read(navigator)
                    delay(SELECTION_POLL_MS)
                }
            }
        return true
    }

    private suspend fun read(navigator: EpubNavigatorFragment) {
        val selection = navigator.currentSelection() ?: return
        val text = selection.locator.text.highlight
            ?.takeIf { it.isNotBlank() } ?: return
        val height = navigator.publicationView.height
        val next =
            ReaderSelection(
                text = text,
                locator = selection.locator.toServerJson(),
                lowerHalf = height > 0 && (selection.rect?.centerY() ?: 0f) > height / 2f,
            )
        if (next != session.selection) session.selection = next
    }

    // An empty menu: nothing for Android to show, while the selection and its handles stay.
    override fun onPrepareActionMode(
        mode: ActionMode,
        menu: Menu,
    ): Boolean {
        menu.clear()
        return true
    }

    override fun onActionItemClicked(
        mode: ActionMode,
        item: MenuItem,
    ): Boolean = false

    override fun onDestroyActionMode(mode: ActionMode) {
        poll?.cancel()
        gone?.cancel()
        gone =
            scope?.launch {
                delay(SELECTION_GONE_MS)
                session.selection = null
            }
    }
}

/** Highlights (decorations), search and the spoken sentence of an EPUB. */
internal class EpubExtras(
    private val navigator: EpubNavigatorFragment,
    private val book: ReadiumBook,
    private val session: ReaderSession,
    private val scope: CoroutineScope,
) : DecorableNavigator.Listener {
    private var searching: Job? = null
    private var drawing: Job? = null

    override fun onDecorationActivated(event: DecorableNavigator.OnActivatedEvent): Boolean {
        session.tappedMark = event.decoration.id
        return true
    }

    /** [base] (turning pages, the contents) plus what only EPUB can do. */
    fun commands(base: ReaderCommands): ReaderCommands =
        object : ReaderCommands by base {
            override fun showMarks(marks: List<ReaderMark>) {
                drawing?.cancel()
                drawing = scope.launch { navigator.applyDecorations(decorations(marks, book), MARKS) }
            }

            override fun goToMark(mark: ReaderMark) {
                scope.launch {
                    val locator = markLocator(mark.locator, book.publication)
                    if (locator != null) navigator.go(locator) else mark.position?.let { base.goTo(it) }
                }
            }

            override fun clearSelection() {
                navigator.clearSelection()
                session.selection = null
            }

            override fun search(query: String) = find(query)

            override fun clearSearch() {
                searching?.cancel()
                session.search = SearchState()
                draw(null, SEARCH)
            }

            override fun showHit(hit: SearchHit) {
                val locator = hit.target.toLocator() ?: return
                navigator.go(locator)
                draw(locator, SEARCH)
            }

            override fun showSentence(sentence: JsonObject?) {
                val locator = sentence?.toLocator()
                if (locator != null) navigator.go(locator)
                draw(locator, SPEECH)
            }

            override suspend fun showVoice(
                sentence: VoiceSentence?,
                turn: Boolean,
                now: () -> Double,
            ) {
                val locator = sentence?.let { voiceLocator(it, book) }
                val mark = locator?.let { Decoration(VOICE, it, Decoration.Style.Highlight(tint = opaque(FOUND_COLOR))) }
                timed({ "voice.draw" }) { navigator.applyDecorations(listOfNotNull(mark), VOICE) }
                if (sentence == null || locator == null || !turn) return
                keepInSight(sentence, now, look = { look(sentence, locator) }) { at ->
                    mark { "voice.turn" }
                    // Through Readium, so that the slide and the keeping of the place know of it.
                    voiceLocator(sentence.restFrom(at), book)?.let { navigator.go(it) }
                }
            }

            /** What of [sentence] is on screen; null also while another chapter is. */
            private suspend fun look(
                sentence: VoiceSentence,
                locator: Locator,
            ): Seen? {
                val shown = navigator.currentLocator.value.href
                if (normalizeHref(shown.path.orEmpty()) != normalizeHref(locator.href.path.orEmpty())) return null
                return seenOf(timed({ "voice.look" }) { navigator.evaluateJavascript(VoiceLook.script(sentence)) })
            }
        }

    private fun draw(
        locator: Locator?,
        group: String,
    ) {
        val decorations =
            listOfNotNull(locator?.let { Decoration(group, it, Decoration.Style.Highlight(tint = opaque(FOUND_COLOR))) })
        scope.launch { navigator.applyDecorations(decorations, group) }
    }

    private fun find(query: String) {
        searching?.cancel()
        session.search = SearchState(query = query, running = true)
        searching =
            scope.launch {
                searchBook(book, query) { session.search = it }
            }
    }

    companion object {
        const val MARKS = "moreader-marks"
        const val SEARCH = "moreader-search"
        const val SPEECH = "moreader-speech"
        const val VOICE = "moreader-voice"
    }
}

/** Where [sentence] is in the book: its file, about where in it, and its words with those beside it. */
internal suspend fun voiceLocator(
    sentence: VoiceSentence,
    book: ReadiumBook,
): Locator? =
    BookPosition(sentence.href, type = BookPosition.EPUB_TYPE, progression = sentence.progression)
        .toReadiumLocator(book.publication, book.format)
        ?.copy(
            text =
                Locator.Text(
                    before = sentence.before.ifEmpty { null },
                    highlight = sentence.text,
                    after = sentence.after.ifEmpty { null },
                ),
        )

/** The colour of a search hit and of the sentence being read. */
private const val FOUND_COLOR = 0xFF8A00

private fun opaque(rgb: Int) = rgb or 0xFF000000.toInt()

/** The decorations of the highlights; one whose chapter is not in this file is left out. */
internal suspend fun decorations(
    marks: List<ReaderMark>,
    book: ReadiumBook,
): List<Decoration> =
    marks.filter { it.highlight }.mapNotNull { mark ->
        val locator = markLocator(mark.locator, book.publication) ?: return@mapNotNull null
        Decoration(mark.id, locator, Decoration.Style.Highlight(tint = opaque(mark.color.rgb)))
    }

/** Looks through the whole book, reporting the hits as they are found, at most [SearchState.MAX_HITS]. */
internal suspend fun searchBook(
    book: ReadiumBook,
    query: String,
    report: (SearchState) -> Unit,
) {
    var state = SearchState(query = query, running = true)
    report(state)
    try {
        val iterator = book.publication.search(query)
        if (iterator == null) {
            report(state.copy(running = false, failed = true))
            return
        }
        try {
            while (state.hits.size < SearchState.MAX_HITS) {
                val page =
                    when (val next = iterator.next()) {
                        is Try.Success -> {
                            next.value
                        }

                        is Try.Failure -> {
                            state = state.copy(failed = true)
                            null
                        }
                    } ?: break
                val hits = state.hits + page.locators.map { it.toHit() }
                state = state.copy(hits = hits.take(SearchState.MAX_HITS), truncated = hits.size > SearchState.MAX_HITS)
                report(state)
            }
            if (state.hits.size >= SearchState.MAX_HITS) state = state.copy(truncated = true)
        } finally {
            iterator.close()
        }
        report(state.copy(running = false))
    } catch (e: CancellationException) {
        throw e
    } catch (_: Exception) {
        report(state.copy(running = false, failed = true))
    }
}

/** A Readium search result as the list shows it, with the locator kept to go there. */
internal fun Locator.toHit(): SearchHit =
    SearchHit(
        before = text.before.orEmpty(),
        match = text.highlight.orEmpty(),
        after = text.after.orEmpty(),
        chapter = title?.takeIf { it.isNotBlank() },
        target = Json.parseToJsonElement(toJSON().toString()) as JsonObject,
    )

private fun JsonObject.toLocator(): Locator? = runCatching { Locator.fromJSON(JSONObject(toString())) }.getOrNull()
