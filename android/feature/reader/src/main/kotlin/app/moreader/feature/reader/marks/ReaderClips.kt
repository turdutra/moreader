package app.moreader.feature.reader.marks

import kotlinx.coroutines.flow.Flow
import kotlinx.serialization.json.JsonObject

/**
 * Clippings of the open book (ADR 0023), which the app keeps: what the reader offers. Text can be quoted where it can
 * be selected (EPUB, MOBI, FB2); a PDF saves whole pages and regions of them.
 */
class ReaderClips(
    /** How many clippings the book has. */
    val count: Flow<Int>,
    /** Saves the selected words or a highlight ([highlightId]); null, or a message when it was refused. */
    val quote: suspend (locator: JsonObject, highlightId: String?) -> String?,
    /** "N clippings in this book". */
    val showList: () -> Unit,
    /** A PDF's "Save page"; the page index is 0 for the first. */
    val savePage: ((pageIndex: Int) -> Unit)? = null,
    /** A PDF's "Save region…". */
    val saveRegion: ((pageIndex: Int) -> Unit)? = null,
)
