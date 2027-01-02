package app.moreader.feature.reader.prefs

import kotlinx.serialization.Serializable

/** The settings of one book kept with "Only for this book". */
@Serializable
data class BookTypography(
    /** Which book, as the app names it. */
    val book: String,
    val prefs: ReaderPrefs,
)

/**
 * The general settings and those of the books that have their own (ADR 0039). Only the typography of a book is its own;
 * the rest (screen, volume keys, time left) is the same everywhere. The most recently used books are at the end, and
 * there are at most [MAX_BOOKS].
 */
data class ScopedPrefs(
    val general: ReaderPrefs = ReaderPrefs(),
    val books: List<BookTypography> = emptyList(),
) {
    fun hasOwn(book: String): Boolean = books.any { it.book == book }

    /** What [book] is shown with. */
    fun of(book: String): ReaderPrefs = books.firstOrNull { it.book == book }?.let { general.withTypography(it.prefs) } ?: general

    /** "Only for this book" switched: on, it starts with what it is shown with; off, the general settings are back. */
    fun setOwn(
        book: String,
        own: Boolean,
    ): ScopedPrefs =
        if (own) {
            copy(books = keep(book, of(book)))
        } else {
            copy(books = books.filterNot { it.book == book })
        }

    /** [book]'s settings changed to [next]: the typography goes to the book when it has its own. */
    fun update(
        book: String,
        next: ReaderPrefs,
    ): ScopedPrefs =
        if (hasOwn(book)) {
            ScopedPrefs(next.withTypography(general), keep(book, next))
        } else {
            copy(general = next)
        }

    private fun keep(
        book: String,
        prefs: ReaderPrefs,
    ) = (books.filterNot { it.book == book } + BookTypography(book, prefs)).takeLast(MAX_BOOKS)

    companion object {
        const val MAX_BOOKS = 200
    }
}
