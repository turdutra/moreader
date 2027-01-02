package app.moreader.feature.reader.pdf

import app.moreader.feature.reader.locator.BookPosition
import app.moreader.feature.reader.locator.clampUnit
import app.moreader.feature.reader.marks.ReaderMark
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.add
import kotlinx.serialization.json.addJsonArray
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.intOrNull
import kotlinx.serialization.json.put
import kotlin.math.abs

/**
 * The locator of a passage on a page (0 for the first), exactly as the web's PDF reader writes a highlight
 * (`annotationLocator` in `PdfReader.svelte`): the page, the place on it, and the words before, in and after.
 */
internal fun highlightLocator(
    page: Int,
    pageCount: Int,
    quote: PageQuote,
): JsonObject =
    buildJsonObject {
        put("href", BookPosition.PDF_HREF)
        put("type", BookPosition.PDF_TYPE)
        put(
            "locations",
            buildJsonObject {
                put("progression", clampUnit(quote.progression))
                put("totalProgression", clampUnit((page + quote.progression) / maxOf(1, pageCount)))
                put("position", page + 1)
            },
        )
        put(
            "text",
            buildJsonObject {
                put("before", quote.before)
                put("highlight", quote.highlight)
                put("after", quote.after)
            },
        )
    }

/** The page (0 for the first) a mark or position is on, in a document of [pageCount] pages. */
internal fun pageOf(
    position: BookPosition?,
    pageCount: Int,
): Int? {
    if (position == null || position.href != BookPosition.PDF_HREF) return null
    val last = maxOf(0, pageCount - 1)
    position.position?.let { return (it - 1).coerceIn(0, last) }
    return position.totalProgression?.let { (kotlin.math.ceil(clampUnit(it) * pageCount).toInt() - 1).coerceIn(0, last) }
}

/**
 * The rectangles of the passage [range] of a page: each of its lines is searched for, and of the places where a line
 * stands the one nearest to where it is expected counts.
 */
internal suspend fun rectsOf(
    pages: PdfPages,
    page: Int,
    text: String,
    range: IntRange,
): List<PageBox> =
    linesOf(text, range).flatMap { (start, line) ->
        pages
            .find(page..page, line)[page]
            ?.minByOrNull { abs(it.index - start) }
            ?.boxes
            .orEmpty()
    }

/** Where a highlight (or a search hit, or a clipping) is drawn: its page and rectangles, or nothing when its words are gone. */
internal suspend fun rectsOfMark(
    pages: PdfPages,
    mark: ReaderMark,
): Pair<Int, List<PageBox>>? {
    val page = pageOf(mark.position, pages.pageCount) ?: return null
    if (mark.quote.isBlank()) return null
    val text = pages.text(page)
    val range = findQuote(text, mark.textBefore, mark.quote, mark.textAfter, mark.position?.progression) ?: return null
    return page to rectsOf(pages, page, text, range)
}

/**
 * The locator of what was selected on a page (0 for the first). The library says the words and their rectangles, not
 * where in the page's text they are: a search for the first line says that, the place whose rectangle is the selected
 * one. The same words twice on a page are told apart this way.
 */
internal suspend fun selectionLocator(
    pages: PdfPages,
    page: Int,
    selected: String,
    first: PageBox?,
): JsonObject {
    val text = pages.text(page)
    val words = partOnPage(text, selected)
    val line = words
        .lineSequence()
        .map { it.trim() }
        .firstOrNull { it.isNotEmpty() }
        .orEmpty()
    val at =
        if (line.isEmpty() || first == null) {
            null
        } else {
            pages
                .find(page..page, line)[page]
                ?.minByOrNull { match ->
                    match.boxes.minOfOrNull { abs(it.top - first.top) * LINE_WEIGHT + abs(it.left - first.left) } ?: Float.MAX_VALUE
                }?.index
        }
    val hint = at?.let { if (text.isEmpty()) 0.0 else it.toDouble() / text.length }
    val range = findQuote(text, "", words, "", hint)
    val quote =
        if (range != null) quoteOf(text, range) else PageQuote("", cleanText(words).trim(), "", clampUnit(hint))
    return highlightLocator(page, pages.pageCount, quote)
}

/** The line counts for more than the place in it. */
private const val LINE_WEIGHT = 100f

/** Where a sentence that is read aloud is: on one page, or over the border to the next ones. */
internal data class Span(
    val page: Int,
    val start: Int,
    val end: Int,
)

/** What the speech engine publishes as the sentence being spoken; [spansOf] reads it back for the page to draw. */
internal fun sentenceJson(spans: List<Span>): JsonObject =
    buildJsonObject {
        put("href", BookPosition.PDF_HREF)
        put(
            "spans",
            buildJsonArray {
                for (span in spans) {
                    addJsonArray {
                        add(span.page)
                        add(span.start)
                        add(span.end)
                    }
                }
            },
        )
    }

internal fun spansOf(sentence: JsonObject?): List<Span> =
    (sentence?.get("spans") as? JsonArray)
        ?.mapNotNull { entry ->
            val numbers = (entry as? JsonArray)?.mapNotNull { (it as? JsonPrimitive)?.intOrNull }
            if (numbers?.size == 3) Span(numbers[0], numbers[1], numbers[2]) else null
        }.orEmpty()
