package app.moreader.feature.reader.pdf

import app.moreader.feature.reader.marks.SearchHit
import app.moreader.feature.reader.marks.SearchState
import kotlinx.coroutines.CancellationException

/** This many pages are searched before what was found so far is shown. */
private const val BATCH = 8

private const val HIT_CONTEXT = 48

/**
 * Searches the whole document, some pages at a time, and says after each batch what was found so far. [label] names
 * the place of a hit (the page).
 */
internal suspend fun searchPdf(
    pages: PdfPages,
    query: String,
    label: (page: Int) -> String,
    report: (SearchState) -> Unit,
) {
    var state = SearchState(query = query, running = true)
    report(state)
    try {
        var from = 0
        while (from < pages.pageCount && !state.truncated) {
            val batch = from until minOf(pages.pageCount, from + BATCH)
            val found = pages.find(batch, query)
            val hits = ArrayList<SearchHit>()
            for (page in found.keys.sorted()) {
                val text = pages.text(page)
                for (match in found.getValue(page)) {
                    hits += hitOf(text, page, pages.pageCount, query, match, label(page))
                }
            }
            if (hits.isNotEmpty() || batch.last + 1 >= pages.pageCount) {
                val all = state.hits + hits
                state = state.copy(hits = all.take(SearchState.MAX_HITS), truncated = all.size > SearchState.MAX_HITS)
                report(state)
            }
            from = batch.last + 1
        }
        report(state.copy(running = false))
    } catch (e: CancellationException) {
        throw e
    } catch (_: Exception) {
        report(state.copy(running = false, failed = true))
    }
}

private fun hitOf(
    text: String,
    page: Int,
    pageCount: Int,
    query: String,
    match: PageMatch,
    label: String,
): SearchHit {
    val hint = if (text.isEmpty()) 0.0 else match.index.toDouble() / text.length
    val range = findQuote(text, "", query, "", hint, ignoreCase = true)
    val quote = if (range != null) quoteOf(text, range) else PageQuote("", query, "", hint.coerceIn(0.0, 1.0))
    val wide = if (range != null) quoteOf(text, range, HIT_CONTEXT) else quote
    return SearchHit(wide.before, wide.highlight, wide.after, label, highlightLocator(page, pageCount, quote))
}
