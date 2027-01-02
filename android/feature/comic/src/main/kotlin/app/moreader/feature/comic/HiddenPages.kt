package app.moreader.feature.comic

import androidx.compose.runtime.compositionLocalOf

// Hidden pages (ADR 0039 slice 13): the credits and advertisements a person hid are skipped. A page keeps its number;
// what is on screen is taken from the list of those that are left. The Kotlin twin of web/src/lib/reader/hiddenPages.ts:
// both are checked against fixtures/comic-hidden.json. `hidden` says for each page, by its number, whether it is.

/** The pages that are not hidden; all of them when every one is. */
fun unhiddenPages(hidden: List<Boolean>): List<Int> {
    val left = hidden.indices.filterNot { hidden[it] }
    return left.ifEmpty { hidden.indices.toList() }
}

/**
 * The pages the reader turns through: all with [show], else those not hidden, and [peek], a hidden page that was asked
 * for (a bookmark or a clipping on it).
 */
fun readingOrder(hidden: List<Boolean>, show: Boolean, peek: Int = -1): List<Int> {
    if (show) return hidden.indices.toList()
    val order = unhiddenPages(hidden)
    return if (peek !in hidden.indices || peek in order) order else (order + peek).sorted()
}

/** [page], or the next one in [order] when it is not in it; the last one past the end. */
fun nextInOrder(order: List<Int>, page: Int): Int = order.firstOrNull { it >= page } ?: order.lastOrNull() ?: 0

/** Where [page] is in [order], counting from 1. */
fun ordinalIn(order: List<Int>, page: Int): Int = order.indexOf(nextInOrder(order, page)) + 1

/** What is saved for a reader on [page]: a page that is not hidden, and how far that is among those (0 to 1). */
data class StoredPage(val page: Int, val fraction: Double)

fun storedPage(hidden: List<Boolean>, page: Int): StoredPage {
    val order = unhiddenPages(hidden)
    val stored = nextInOrder(order, page)
    return StoredPage(stored, if (order.isEmpty()) 0.0 else ordinalIn(order, stored).toDouble() / order.size)
}

/** The app's side of hidden pages, handed down to the reader so that its parameters stay as they are. */
data class ComicHiding(
    /** Which pages are hidden, as soon as the list is there. */
    val onPages: (hidden: List<Boolean>) -> Unit = {},
    /** "Hide this page" and "Show this page again", by the server's page index; null: this user may not. */
    val onHide: ((page: Int) -> Unit)? = null,
    val onShow: ((page: Int) -> Unit)? = null,
    /** The page (1-based) of the clipping the reader was opened at: on screen also when it is hidden. */
    val asked: Int? = null,
)

val LocalComicHiding = compositionLocalOf { ComicHiding() }
