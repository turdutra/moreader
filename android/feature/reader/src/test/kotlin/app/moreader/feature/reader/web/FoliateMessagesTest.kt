package app.moreader.feature.reader.web

import app.moreader.feature.reader.PageAction
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class FoliateMessagesTest {
    @Test fun `ready and actions`() {
        assertEquals(FoliateEvent.Ready, FoliateMessages.parse("""{"type":"ready"}"""))
        assertEquals(FoliateEvent.Action(PageAction.Next), FoliateMessages.parse("""{"type":"action","action":"next"}"""))
        assertEquals(FoliateEvent.Action(PageAction.Previous), FoliateMessages.parse("""{"type":"action","action":"prev"}"""))
        assertEquals(FoliateEvent.Action(PageAction.ToggleChrome), FoliateMessages.parse("""{"type":"action","action":"toggle-chrome"}"""))
        assertNull(FoliateMessages.parse("""{"type":"action","action":"format-disk"}"""))
    }

    @Test fun `opened carries the table of contents`() {
        val e =
            FoliateMessages.parse(
                """{"type":"opened","title":"T","rtl":true,"fixedLayout":false,
                   "toc":[{"label":" One ","href":"3","subitems":[{"label":"","href":"4"}]},{"href":"5"},{"label":"no href"}]}""",
            ) as FoliateEvent.Opened
        assertEquals("T", e.title)
        assertEquals(true, e.rtl)
        assertEquals(
            listOf(TocEntry("One", "3", listOf(TocEntry("—", "4"))), TocEntry("—", "5")),
            e.toc,
        )
    }

    @Test fun `relocate is clamped and needs a section and a fraction`() {
        val e =
            FoliateMessages.parse(
                """{"type":"relocate","href":"12","sectionIndex":12,"sectionCount":40,"progression":1.7,"fraction":0.31,"cfi":"epubcfi(/6/2)","title":"Part 2"}""",
            ) as FoliateEvent.Relocated
        assertEquals(FoliateEvent.Relocated("12", 12, 40, 1.0, 0.31, "epubcfi(/6/2)", "Part 2"), e)
        assertNull(
            (
                FoliateMessages.parse(
                    """{"type":"relocate","href":"1","fraction":0.5,"progression":null}""",
                ) as FoliateEvent.Relocated
            ).progression,
        )
        assertNull(FoliateMessages.parse("""{"type":"relocate","fraction":0.5}"""))
        assertNull(FoliateMessages.parse("""{"type":"relocate","href":"1"}"""))
        assertNull(FoliateMessages.parse("""{"type":"relocate","href":"1","fraction":"0.5"}"""))
    }

    @Test fun `errors are shortened and unknown or malformed messages ignored`() {
        assertEquals(
            300,
            (FoliateMessages.parse("""{"type":"error","message":"${"x".repeat(900)}"}""") as FoliateEvent.Failed).message.length,
        )
        assertEquals(
            FoliateEvent.ExternalLink("https://example.org"),
            FoliateMessages.parse("""{"type":"external","url":"https://example.org"}"""),
        )
        for (bad in listOf(
            null,
            "",
            "nope",
            "[]",
            "5",
            """{"type":"eval","code":"1"}""",
            """{"type":5}""",
            """{}""",
        )) {
            assertNull(bad, FoliateMessages.parse(bad))
        }
        assertNull(FoliateMessages.parse("x".repeat(1_000_001)))
    }

    @Test fun `a tapped picture is a size and a hash, never bytes`() {
        val hash = "a".repeat(64)
        assertEquals(
            FoliateEvent.Picture(12, hash, "A map"),
            FoliateMessages.parse("""{"type":"picture","size":12,"sha256":"$hash","alt":"A map"}"""),
        )
        for (bad in listOf(
            """{"type":"picture","size":0,"sha256":"$hash","alt":null}""",
            """{"type":"picture","size":1.5,"sha256":"$hash","alt":null}""",
            """{"type":"picture","size":99999999,"sha256":"$hash","alt":null}""",
            """{"type":"picture","size":12,"sha256":"xyz","alt":null}""",
            """{"type":"picture","size":12,"sha256":"$hash","alt":null,"data":"AAAA"}""",
        )) {
            assertNull(bad, FoliateMessages.parse(bad))
        }
    }
}
