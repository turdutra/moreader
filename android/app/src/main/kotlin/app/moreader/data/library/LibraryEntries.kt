package app.moreader.data.library

/*
 * Books and series in one list (ADR 0034), for what the app lists itself: the stored library, "On this phone" and the
 * books from the phone. The server does the same online (`server/crates/db/src/library.rs`), so the grouping and the
 * order here must not differ from it. No Android, no IO.
 *
 * A card stands for the books that match: one matching book of a series (or a book of none) is that book, two or more
 * of one series are the series.
 */

/** One card: the matching books it stands for, a series' in reading order. */
data class LibraryGroup(
    /** What the card is placed by among the others, see [entryOrder]. */
    val values: SortValues,
    val bookIds: List<Long>,
) {
    /** The series, when the card is one. */
    val seriesId: Long? get() = values.seriesId
}

/** [books] are the ones that match, in any order; the result is in [sort]'s order. */
fun groupEntries(
    books: List<SortValues>,
    sort: LibrarySort,
): List<LibraryGroup> {
    val series = HashMap<Long, MutableList<SortValues>>()
    val groups = ArrayList<LibraryGroup>(books.size)
    for (book in books) {
        val id = book.seriesId
        if (id == null) groups += bookGroup(book) else series.getOrPut(id) { ArrayList() }.add(book)
    }
    for ((id, members) in series) {
        groups +=
            if (members.size == 1) {
                bookGroup(members[0])
            } else {
                val read = members.sortedWith(READING_ORDER)
                LibraryGroup(seriesValues(id, read), read.map { it.id })
            }
    }
    val order = entryOrder(sort)
    groups.sortWith { a, b -> order.compare(a.values, b.values) }
    return groups
}

private fun bookGroup(book: SortValues) = LibraryGroup(book.asEntry(), listOf(book.id))

/** A book as a card of its own: that it belongs to a series places it nowhere. */
fun SortValues.asEntry(): SortValues = if (seriesId == null) this else copy(seriesId = null, seriesName = null)

/**
 * What a series is compared by, from its matching books [read] (in reading order): its name against titles, the author
 * of the first book, the newest book added and published, the best rating and the latest read.
 */
fun seriesValues(
    seriesId: Long,
    read: List<SortValues>,
): SortValues {
    val name = read.firstNotNullOfOrNull { it.seriesName }.orEmpty()
    return SortValues(
        id = seriesId,
        title = name,
        author = read.firstOrNull()?.author,
        addedAt = read.mapNotNull { it.addedAt }.maxOrNull(),
        lastReadAt = read.mapNotNull { it.lastReadAt }.maxOrNull(),
        publishedYear = read.mapNotNull { it.publishedYear }.maxOrNull(),
        rating = read.mapNotNull { it.rating }.maxOrNull(),
        seriesId = seriesId,
        seriesName = name,
    )
}

/**
 * The reading order of the books of a series, as the server's: those without any number last, then by volume, chapter
 * and place in the series, then by title.
 */
val READING_ORDER: Comparator<SortValues> =
    compareBy<SortValues> { it.volume == null && it.chapter == null }
        .thenBy(nullsLast<Double>()) { it.volume }
        .thenBy(nullsLast<Double>()) { it.chapter }
        .thenBy(nullsLast<Double>()) { it.seriesIndex }
        // The server compares the titles of books that have no number at all as they are written, not folded.
        .thenBy { if (it.volume == null && it.chapter == null && it.seriesIndex == null) it.title.lowercase() else it.foldedTitle }
        .thenBy { it.id }

/**
 * The order of the cards. [SortValues.seriesId] is set on a series card only. Ties end with the name, books before
 * series, and the id.
 */
fun entryOrder(sort: LibrarySort): Comparator<SortValues> {
    val down = sort.descending
    val name = compareBy<SortValues> { it.foldedTitle }.thenBy { it.seriesId != null }.thenBy { it.id }
    return when (sort.key) {
        SortKey.Title, SortKey.Shelf -> {
            if (down) name.reversed() else name
        }

        // Series first, by name; then the books, by title.
        SortKey.Series -> {
            compareBy<SortValues> { it.seriesId == null }
                .then(present(down) { if (it.seriesId != null) it.foldedTitle else null })
                .then(name)
        }

        SortKey.Author -> {
            present(down) { it.foldedAuthor }.then(name)
        }

        SortKey.Added -> {
            present(down) { it.addedAt }.then(name)
        }

        SortKey.LastRead -> {
            present(down) { it.lastReadAt }.then(name)
        }

        SortKey.Published -> {
            present(down) { it.publishedYear }.then(name)
        }

        SortKey.Rating -> {
            present(down) { it.rating }.then(name)
        }
    }
}
