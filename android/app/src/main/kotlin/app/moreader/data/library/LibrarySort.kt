package app.moreader.data.library

import java.text.Normalizer
import java.util.Locale

/*
 * The order of the Library (ADR 0023, "Also decided on 2026-12-22"). The server sorts its pages; the phone sorts what it
 * has stored, and places its own books among the server's, by the same rules: text without regard to case and accents,
 * books without the value last in both directions, ties by title. No Android, no IO.
 */

enum class SortKey(
    val wire: String,
    /** Newest and best come first unless reversed. */
    val descendingByDefault: Boolean,
    /** An older server (without the sorts of this ADR) knows it too. */
    val old: Boolean = true,
) {
    Title("title", false),
    Author("author", false, old = false),
    Added("added", true),
    LastRead("last_read", true),
    Published("published", true, old = false),
    Series("series", false),
    Rating("rating", true),

    /** The order of the one reading list the filter keeps to (ADR 0036); never a default. */
    Shelf("shelf", false, old = false),
}

data class LibrarySort(
    val key: SortKey = SortKey.Title,
    /** The opposite of the key's own direction. */
    val reversed: Boolean = false,
) {
    /** As `sort` of `GET /works` and the account's `library_sort` write it. */
    val wire: String get() = (if (reversed) "-" else "") + key.wire

    /** For the arrow next to the choice. */
    val descending: Boolean get() = key.descendingByDefault != reversed

    /** Choosing the active key again turns it around; another starts in its own direction. */
    fun choose(next: SortKey): LibrarySort =
        when {
            next == SortKey.Shelf -> LibrarySort(next)
            next == key -> copy(reversed = !reversed)
            else -> LibrarySort(next)
        }

    val comparator: Comparator<SortValues> get() = comparatorOf(this)

    companion object {
        val DEFAULT = LibrarySort()

        /** Null or something unknown: by title. */
        fun parse(wire: String?): LibrarySort {
            val name = wire?.removePrefix("-")
            val key = SortKey.entries.firstOrNull { it.wire == name } ?: return DEFAULT
            return LibrarySort(key, reversed = wire?.startsWith("-") == true)
        }
    }
}

/** What a book is sorted by. */
data class SortValues(
    val id: Long,
    val title: String,
    /** The first author. */
    val author: String? = null,
    /** Unix seconds. */
    val addedAt: Long? = null,
    val lastReadAt: Long? = null,
    val publishedYear: Int? = null,
    /** Half stars. */
    val rating: Int? = null,
    val seriesId: Long? = null,
    val seriesName: String? = null,
    val volume: Double? = null,
    val chapter: Double? = null,
    val seriesIndex: Double? = null,
) {
    internal val foldedTitle: String by lazy { foldForSort(title) }
    internal val foldedAuthor: String? by lazy { author?.let(::foldForSort) }
    internal val foldedSeries: String? by lazy { seriesName?.let(::foldForSort) }
}

/** The server's folding (`domain::link::fold`): no case, no accents of Latin and Greek letters, no punctuation. */
fun foldForSort(text: String): String {
    val cased = text.uppercase(Locale.ROOT).lowercase(Locale.ROOT)
    val out = StringBuilder(cased.length)
    var base = ' '.code
    var space = false
    Normalizer.normalize(cased, Normalizer.Form.NFKD).codePoints().forEach { c ->
        val type = Character.getType(c)
        if (type == Character.NON_SPACING_MARK.toInt() || type == Character.COMBINING_SPACING_MARK.toInt() ||
            type == Character.ENCLOSING_MARK.toInt()
        ) {
            if (base >= FIRST_MARK_KEPT) out.appendCodePoint(c)
        } else {
            base = c
            if (c == '\''.code || c == '’'.code || c == '‘'.code || c == 'ʼ'.code || c == '`'.code) return@forEach
            val symbol = c == '+'.code || (c == '#'.code && !space && out.isNotEmpty() && out.last().isLetter())
            if (Character.isLetterOrDigit(c) || symbol) {
                if (space && out.isNotEmpty()) out.append(' ')
                space = false
                out.appendCodePoint(c)
            } else {
                space = true
            }
        }
    }
    return Normalizer.normalize(out, Normalizer.Form.NFC)
}

/** Below this, a letter's marks are accents. */
private const val FIRST_MARK_KEPT = 0x400

/** Values that are there before the ones that are not, whatever the direction. */
internal fun <T : Comparable<T>> present(
    descending: Boolean,
    value: (SortValues) -> T?,
): Comparator<SortValues> =
    Comparator { a, b ->
        val x = value(a)
        val y = value(b)
        when {
            x == null && y == null -> 0
            x == null -> 1
            y == null -> -1
            descending -> y.compareTo(x)
            else -> x.compareTo(y)
        }
    }

private val BY_TITLE: Comparator<SortValues> = compareBy<SortValues> { it.foldedTitle }.thenBy { it.id }

private fun comparatorOf(sort: LibrarySort): Comparator<SortValues> {
    val down = sort.descending
    return when (sort.key) {
        // The list in a shelf's order is put together from the shelf itself.
        SortKey.Title, SortKey.Shelf -> {
            if (down) BY_TITLE.reversed() else BY_TITLE
        }

        SortKey.Author -> {
            present(down) { it.foldedAuthor }.then(BY_TITLE)
        }

        SortKey.Added -> {
            present(down) { it.addedAt }.then(BY_TITLE)
        }

        SortKey.LastRead -> {
            present(down) { it.lastReadAt }.then(BY_TITLE)
        }

        SortKey.Published -> {
            present(down) { it.publishedYear }.then(BY_TITLE)
        }

        SortKey.Rating -> {
            present(down) { it.rating }.then(BY_TITLE)
        }

        SortKey.Series -> {
            Comparator<SortValues> { a, b -> (a.seriesId == null).compareTo(b.seriesId == null) }
                .then(present(down) { it.foldedSeries })
                .then(present(false) { it.seriesId })
                // Books of a series that have neither number come after those that have one.
                .thenBy { it.volume == null && it.chapter == null }
                .then(present(down) { it.volume })
                .then(present(down) { it.chapter })
                .then(present(down) { it.seriesIndex })
                .then(BY_TITLE)
        }
    }
}

/** The orders of the Series view. */
enum class SeriesSortKey(
    val wire: String,
    val descendingByDefault: Boolean,
) {
    Name("name", false),
    Added("added", true),
    LastRead("last_read", true),
}

data class SeriesSort(
    val key: SeriesSortKey = SeriesSortKey.Name,
    val reversed: Boolean = false,
) {
    val wire: String get() = (if (reversed) "-" else "") + key.wire

    val descending: Boolean get() = key.descendingByDefault != reversed

    fun choose(next: SeriesSortKey): SeriesSort = if (next == key) copy(reversed = !reversed) else SeriesSort(next)

    companion object {
        /** What the Series view starts with: the Library's default, where it has that order; else by name. */
        fun of(sort: LibrarySort): SeriesSort =
            when (sort.key) {
                SortKey.Title -> SeriesSort(SeriesSortKey.Name, sort.reversed)
                SortKey.Added -> SeriesSort(SeriesSortKey.Added, sort.reversed)
                SortKey.LastRead -> SeriesSort(SeriesSortKey.LastRead, sort.reversed)
                else -> SeriesSort()
            }
    }
}
