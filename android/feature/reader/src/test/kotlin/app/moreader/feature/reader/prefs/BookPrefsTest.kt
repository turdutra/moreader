package app.moreader.feature.reader.prefs

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class BookPrefsTest {
    @Test fun `only this book keeps the typography with the book, and off gives the general one back`() {
        var scoped = ScopedPrefs(ReaderPrefs(fontPercent = 110)).setOwn("1/5", true)
        scoped = scoped.update("1/5", scoped.of("1/5").copy(fontPercent = 150, justified = true, volumeKeys = true))

        assertEquals(150, scoped.of("1/5").fontPercent)
        assertTrue(scoped.of("1/5").justified)
        // Another book, and the general settings: the typography is untouched, the volume keys are not the book's.
        assertEquals(110, scoped.of("1/6").fontPercent)
        assertFalse(scoped.of("1/6").justified)
        assertTrue(scoped.of("1/6").volumeKeys)

        scoped = scoped.setOwn("1/5", false)
        assertEquals(110, scoped.of("1/5").fontPercent)
        assertFalse(scoped.hasOwn("1/5"))
    }

    @Test fun `without the switch a change is the general one`() {
        val scoped = ScopedPrefs().update("1/5", ReaderPrefs(theme = ReaderTheme.Sepia))
        assertEquals(ReaderTheme.Sepia, scoped.general.theme)
        assertFalse(scoped.hasOwn("1/5"))
    }

    @Test fun `at most two hundred books, those changed last`() {
        var scoped = ScopedPrefs()
        for (i in 0 until ScopedPrefs.MAX_BOOKS) scoped = scoped.setOwn("b$i", true)
        // Using the first again keeps it.
        scoped = scoped.update("b0", scoped.of("b0").copy(fontPercent = 120))
        scoped = scoped.setOwn("new", true)

        assertEquals(ScopedPrefs.MAX_BOOKS, scoped.books.size)
        assertTrue(scoped.hasOwn("b0"))
        assertTrue(scoped.hasOwn("new"))
        assertFalse(scoped.hasOwn("b1"))
    }
}
