package app.moreader.repo

import app.moreader.data.repo.plainText
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class PlainTextTest {
    @Test fun `plain text is only trimmed`() {
        assertEquals("Just words.\nSecond line.", plainText("  Just words.\nSecond line.  "))
    }

    @Test fun `tags go and paragraphs stay apart`() {
        assertEquals("One.\n\nTwo.", plainText("<p>One.</p><p>Two.</p>"))
    }

    @Test fun `entities are decoded and breaks become newlines`() {
        assertEquals("Tom & Jerry\nOnce <upon>", plainText("Tom &amp; Jerry<br>Once &lt;upon&gt;"))
    }

    @Test fun `emphasis markup is dropped but its text kept`() {
        assertEquals("A bold claim", plainText("A <b>bold</b> <i>claim</i>"))
    }

    @Test fun `a lone ampersand in plain text survives`() {
        assertEquals("Rock & Roll", plainText("Rock & Roll"))
    }
}
