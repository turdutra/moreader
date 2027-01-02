package app.moreader.feature.reader

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** The same cases as `web/src/lib/reading/screens.test.ts`. */
class ScreenTest {
    @Test
    fun `counts the screens left from a screen's share of the chapter`() {
        val screen = Screen.of(0.4, 0.6, at = 0.2, size = 0.1)!!
        assertEquals(0.44, screen.from, 1e-9)
        assertEquals(0.46, screen.to, 1e-9)
        assertEquals(7 to 27, screen.left(null))
    }

    @Test
    fun `a chapter of one screen takes the last full one`() {
        val screen = Screen.of(0.0, 0.01, at = 0.0, size = 1.0)!!
        assertEquals(null to null, screen.left(null))
        assertEquals(0 to 99, screen.left(0.01))
        assertNull(Screen.of(0.0, 1.0, at = null, size = 0.1))
    }
}
