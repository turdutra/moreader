package app.moreader.feature.reader

import org.junit.Assert.assertEquals
import org.junit.Test

class TapActionTest {
    @Test fun `the outer quarters turn pages and the middle half shows the bars`() {
        assertEquals(PageAction.Previous, tapAction(10f, 400f, rtl = false))
        assertEquals(PageAction.ToggleChrome, tapAction(200f, 400f, rtl = false))
        assertEquals(PageAction.Next, tapAction(390f, 400f, rtl = false))
    }

    @Test fun `right to left books turn the other way`() {
        assertEquals(PageAction.Next, tapAction(10f, 400f, rtl = true))
        assertEquals(PageAction.Previous, tapAction(390f, 400f, rtl = true))
    }

    @Test fun `edges of the zones and a zero width`() {
        assertEquals(PageAction.ToggleChrome, tapAction(100f, 400f, rtl = false))
        assertEquals(PageAction.ToggleChrome, tapAction(300f, 400f, rtl = false))
        assertEquals(PageAction.ToggleChrome, tapAction(5f, 0f, rtl = false))
    }

    @Test fun `the zones are the web client's`() {
        val web = TestFiles.repo.resolve("web/src/lib/reader/pageActions.ts").readText()
        assertEquals(true, web.contains("f < 0.25") && web.contains("f > 0.75"))
    }
}
