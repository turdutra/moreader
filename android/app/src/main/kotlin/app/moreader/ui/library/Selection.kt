package app.moreader.ui.library

import java.io.ByteArrayOutputStream

/** The most books one selection holds (ADR 0028). */
const val MAX_SELECTION = 10_000

/**
 * What is selected in the Library (ADR 0028): books of the Books view, or series of the Series view. [ids] keep the
 * order they were selected in.
 */
data class Selection(
    val view: LibraryView = LibraryView.Books,
    val ids: Set<Long> = emptySet(),
    /** Selecting: a tap selects instead of opening. True with nothing selected after "Select". */
    val active: Boolean = false,
) {
    fun toggle(
        view: LibraryView,
        id: Long,
    ): Selection {
        if (!active || view != this.view) return Selection(view, setOf(id), active = true)
        if (id !in ids) return add(view, listOf(id))
        val left = LinkedHashSet(ids).apply { remove(id) }
        // Taking the last one away ends it, as everywhere in Android.
        return if (left.isEmpty()) Selection() else copy(ids = left)
    }

    /** A series card (ADR 0034): selects all the books it stands for, or takes them all away when they all were. */
    fun toggleAll(
        view: LibraryView,
        books: List<Long>,
    ): Selection {
        if (books.isEmpty()) return this
        if (!active || view != this.view || !ids.containsAll(books)) return add(view, books)
        val left = LinkedHashSet(ids).apply { removeAll(books.toHashSet()) }
        return if (left.isEmpty()) Selection() else copy(ids = left)
    }

    fun add(
        view: LibraryView,
        more: List<Long>,
    ): Selection {
        val all = LinkedHashSet(if (view == this.view) ids else emptySet())
        for (id in more) {
            if (all.size >= MAX_SELECTION) break
            all.add(id)
        }
        return Selection(view, all, active = true)
    }
}

/**
 * The ids as few bytes, for the saved state: 10,000 longs as they are would be 80 kB of the little a process may keep,
 * the differences from one to the next mostly take one or two bytes.
 */
internal fun encodeIds(ids: Collection<Long>): ByteArray {
    val out = ByteArrayOutputStream(ids.size * 2)
    var last = 0L
    for (id in ids) {
        val step = id - last
        var value = (step shl 1) xor (step shr 63)
        while (value and 0x7fL.inv() != 0L) {
            out.write(((value and 0x7f) or 0x80).toInt())
            value = value ushr 7
        }
        out.write(value.toInt())
        last = id
    }
    return out.toByteArray()
}

internal fun decodeIds(bytes: ByteArray): Set<Long> {
    val ids = LinkedHashSet<Long>()
    var last = 0L
    var value = 0L
    var shift = 0
    for (byte in bytes) {
        value = value or ((byte.toLong() and 0x7f) shl shift)
        if (byte.toInt() and 0x80 != 0) {
            shift += 7
        } else {
            last += (value ushr 1) xor -(value and 1)
            ids.add(last)
            value = 0
            shift = 0
        }
    }
    return ids
}
