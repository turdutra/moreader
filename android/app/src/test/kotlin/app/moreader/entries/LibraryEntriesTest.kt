package app.moreader.entries

import app.moreader.data.library.LibraryGroup
import app.moreader.data.library.LibrarySort
import app.moreader.data.library.READING_ORDER
import app.moreader.data.library.SortValues
import app.moreader.data.library.groupEntries
import app.moreader.support.summary
import app.moreader.ui.library.LibraryView
import app.moreader.ui.library.Selection
import app.moreader.ui.library.mixEntries
import org.junit.Assert.assertEquals
import org.junit.Test

/**
 * The shelf of `server/crates/api/tests/library_entries.rs`: two series of two books (`Middle`, `Zeta`), a series of
 * one (`Solo`) and books without, with equal and missing values in every order. A book is also titled as the series
 * `Middle`. What the phone makes of it has to be what the server answers there.
 */
internal object Shelf {
    const val MIDDLE = 1L
    const val SOLO = 2L
    const val ZETA = 3L
    private val names = mapOf(MIDDLE to "Middle", SOLO to "Solo", ZETA to "Zeta")

    private fun book(
        id: Long,
        title: String,
        author: String?,
        series: Long?,
        volume: Double,
        added: Long,
        year: Int? = null,
        rating: Int? = null,
        read: Long? = null,
    ) = SortValues(
        id = id,
        title = title,
        author = author,
        addedAt = added,
        lastReadAt = read,
        publishedYear = year,
        rating = rating,
        seriesId = series,
        seriesName = series?.let { names.getValue(it) },
        volume = series?.let { volume },
    )

    val books =
        listOf(
            book(1, "Zulu", "Young", MIDDLE, 1.0, 10, 1990, 4, 100),
            book(2, "Apple", "Adams", MIDDLE, 2.0, 50, 2000, 8, 50),
            book(3, "Delta", "Brown", SOLO, 1.0, 20),
            book(4, "Alpha", "Brown", null, 1.0, 20, 2000, 8),
            book(5, "Middle", "Young", null, 1.0, 50, read = 100),
            book(6, "Omega", null, null, 1.0, 30, 1980, 4, 70),
            book(7, "Kappa", "Adams", ZETA, 1.0, 40),
            book(8, "Lambda", "Adams", ZETA, 2.0, 40),
        )

    /** Each sort's cards as the server orders them: a book by its title, a series in brackets. */
    val orders =
        mapOf(
            "title" to "Alpha Delta Middle [Middle] Omega [Zeta]",
            "-title" to "[Zeta] Omega [Middle] Middle Delta Alpha",
            "author" to "[Zeta] Alpha Delta Middle [Middle] Omega",
            "-author" to "Middle [Middle] Alpha Delta [Zeta] Omega",
            "added" to "Middle [Middle] [Zeta] Omega Alpha Delta",
            "-added" to "Alpha Delta Omega [Zeta] Middle [Middle]",
            "published" to "Alpha [Middle] Omega Delta Middle [Zeta]",
            "-published" to "Omega Alpha [Middle] Delta Middle [Zeta]",
            "rating" to "Alpha [Middle] Omega Delta Middle [Zeta]",
            "-rating" to "Omega Alpha [Middle] Delta Middle [Zeta]",
            "last_read" to "Middle [Middle] Omega Alpha Delta [Zeta]",
            "-last_read" to "Omega Middle [Middle] Alpha Delta [Zeta]",
            "series" to "[Middle] [Zeta] Alpha Delta Middle Omega",
            "-series" to "[Zeta] [Middle] Alpha Delta Middle Omega",
        )
}

class LibraryEntriesTest {
    private fun names(groups: List<LibraryGroup>) =
        groups.joinToString(" ") { group ->
            if (group.seriesId != null) "[${group.values.title}]" else Shelf.books.first { it.id == group.bookIds.single() }.title
        }

    @Test fun `every order is the server's`() {
        for ((wire, expected) in Shelf.orders) {
            val groups = groupEntries(Shelf.books.shuffled(java.util.Random(7)), LibrarySort.parse(wire))
            assertEquals(wire, expected, names(groups))
        }
    }

    @Test fun `one matching book of a series is that book, two are the series`() {
        val one = groupEntries(Shelf.books.filter { it.id != 2L }, LibrarySort.DEFAULT)
        assertEquals("Alpha Delta Middle Omega [Zeta] Zulu", names(one))
        val none = groupEntries(emptyList(), LibrarySort.DEFAULT)
        assertEquals(emptyList<LibraryGroup>(), none)
    }

    @Test fun `the books of a series card are in reading order`() {
        fun book(
            id: Long,
            title: String,
            volume: Double? = null,
            chapter: Double? = null,
            index: Double? = null,
        ) = SortValues(id, title, volume = volume, chapter = chapter, seriesIndex = index, seriesId = 1, seriesName = "S")
        val books =
            listOf(
                book(1, "b special"),
                book(2, "A special"),
                book(3, "two", volume = 2.0),
                book(4, "chapter", chapter = 5.0),
                book(5, "one", volume = 1.0),
                book(6, "placed", index = 3.0),
            )
        assertEquals(listOf(5L, 3L, 4L, 6L, 2L, 1L), groupEntries(books, LibrarySort.DEFAULT).single().bookIds)
        assertEquals(listOf(5L, 3L, 4L, 6L, 2L, 1L), books.sortedWith(READING_ORDER).map { it.id })
    }

    @Test fun `phone books are placed among cards, past one whose values are not known`() {
        val phone = listOf(summary(-1, "Bravo"), summary(-2, "Zoo"))
        val server = listOf(SortValues(1, "Alpha"), null, SortValues(3, "Charlie"))
        val mixed = mixEntries(server, phone, LibrarySort.DEFAULT, complete = true)
        assertEquals(listOf(0L, 1L, -1L, 2L, -2L), mixed.map { it.phone?.id ?: it.index.toLong() })
    }

    @Test fun `a series card selects all its books, and a second time takes them away`() {
        var selection = Selection().toggleAll(LibraryView.Books, listOf(1, 2))
        assertEquals(setOf(1L, 2L), selection.ids)
        selection = selection.toggle(LibraryView.Books, 1)
        // Selected in part: the rest is added.
        selection = selection.toggleAll(LibraryView.Books, listOf(1, 2))
        assertEquals(setOf(1L, 2L), selection.ids)
        selection = selection.toggle(LibraryView.Books, 9).toggleAll(LibraryView.Books, listOf(1, 2))
        assertEquals(setOf(9L), selection.ids)
        assertEquals(Selection(), selection.toggleAll(LibraryView.Books, listOf(9)))
    }
}
