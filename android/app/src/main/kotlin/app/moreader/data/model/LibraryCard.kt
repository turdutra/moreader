package app.moreader.data.model

import app.moreader.data.library.SortValues

/** What one card of the Library shows: a book ([WorkSummary]) or a series ([SeriesEntry], ADR 0034). */
sealed interface LibraryCard {
    /** The book's id, or the series'. */
    val id: Long

    /** Unlike [id], never the same for a book and a series: the key of the grid. */
    val cardKey: Any

    /** What the card is placed by; null when the phone does not know it. */
    val sorting: SortValues?
}

/** A series among the books: at least two of its books match. */
data class SeriesEntry(
    override val id: Long,
    val name: String,
    /** How many books the series has, how many of them match and how many were finished. */
    val workCount: Int,
    val matchingCount: Int,
    val finishedCount: Int,
    /** Absolute thumbnail URL, or null. */
    val coverUrl: String?,
    override val sorting: SortValues? = null,
    /** The formats of its books (hidden ones aside), in the order of their names; empty when not known. */
    val kinds: List<ItemKind> = emptyList(),
) : LibraryCard {
    override val cardKey: Any get() = seriesKey(id)

    companion object {
        fun seriesKey(id: Long) = "series-$id"
    }
}
