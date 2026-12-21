package app.moreader.feature.reader.marks

import kotlinx.serialization.json.JsonObject

/** What the reader selected in the book, as either engine reports it. It changes while the handles move. */
data class ReaderSelection(
    /** Exactly the selected text. */
    val text: String,
    /** Where it is, ready to be stored as a highlight (`text.highlight` is [text]). */
    val locator: JsonObject,
    /** True when it sits in the lower half of the screen: the panel then opens at the top, out of the way. */
    val lowerHalf: Boolean,
)

/** One hit of the search inside the book. */
data class SearchHit(
    val before: String,
    val match: String,
    val after: String,
    /** The chapter's title, when the engine knows it. */
    val chapter: String?,
    /** What the engine needs to go there: a Readium locator, or `{"cfi": ...}` from foliate-js. */
    val target: JsonObject,
)

/** The search inside the open book: the words, the hits found so far and whether it is still looking. */
data class SearchState(
    val query: String = "",
    val hits: List<SearchHit> = emptyList(),
    val running: Boolean = false,
    /** More hits exist than [MAX_HITS] (the list stops there). */
    val truncated: Boolean = false,
    val failed: Boolean = false,
) {
    companion object {
        const val MAX_HITS = 500

        /** Fewer characters than this would match nearly everything. */
        const val MIN_QUERY = 2
        const val MAX_QUERY = 200
    }
}
