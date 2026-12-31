package app.moreader.feature.reader.web

import app.moreader.feature.reader.locator.BookPosition
import app.moreader.feature.reader.marks.HighlightColor
import app.moreader.feature.reader.marks.ReaderMark
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The messages and commands of ADR 0020 on the WebView bridge: only the exact shapes get through (ADR 0013). */
class Reader2BridgeTest {
    private val cfi = "epubcfi(/6/4!/4/2,/1:0,/1:5)"

    private val selection =
        """{"type":"selection","text":"figure it out","before":"I could not ","after":" alone","cfi":"$cfi",""" +
            """"href":"3","progression":0.25,"fraction":0.4,"title":"Chapter 1","lowerHalf":true}"""

    private fun parse(text: String) = FoliateMessages.parse(text)

    @Test fun `a selection carries what a highlight needs`() {
        val event = parse(selection) as FoliateEvent.Selected
        assertEquals("figure it out", event.selection.text)
        assertTrue(event.selection.lowerHalf)
        val locator = event.selection.locator
        val position = BookPosition.fromJson(locator)!!
        assertEquals("3", position.href)
        assertEquals(cfi, position.cfi)
        assertEquals(0.4, position.totalProgression!!, 0.0)
        assertEquals(0.25, position.progression!!, 0.0)
        val text = locator["text"]!!.jsonObject
        assertEquals("figure it out", text["highlight"]!!.jsonPrimitive.content)
        assertEquals("I could not ", text["before"]!!.jsonPrimitive.content)
    }

    @Test fun `a selection without a title or chapter progression is still one`() {
        val bare = selection.replace("\"progression\":0.25", "\"progression\":null").replace("\"title\":\"Chapter 1\"", "\"title\":null")
        assertNotNull(parse(bare))
    }

    @Test fun `a selection with anything out of place is ignored`() {
        val wrong =
            listOf(
                selection.replace("\"lowerHalf\":true", "\"lowerHalf\":\"true\""),
                selection.replace("\"fraction\":0.4", "\"fraction\":1.4"),
                selection.replace("\"fraction\":0.4", "\"fraction\":\"0.4\""),
                selection.replace("\"progression\":0.25", "\"progression\":-1"),
                selection.replace(cfi, "javascript:alert(1)"),
                selection.replace("\"href\":\"3\"", "\"href\":3"),
                selection.replace("\"text\":\"figure it out\"", "\"text\":\"   \""),
                selection.replace("\"text\":\"figure it out\"", "\"text\":\"${"a".repeat(8_001)}\""),
                selection.replace("\"before\":\"I could not \"", "\"before\":\"${"a".repeat(401)}\""),
                selection.dropLast(1) + ",\"extra\":1}",
                selection.replace("\"title\":\"Chapter 1\"", "\"title\":{}"),
            )
        for (message in wrong) assertNull(message.take(120), parse(message))
    }

    @Test fun `a link says where it leads and the note behind it`() {
        assertEquals(
            FoliateEvent.Link("#n1", "The note.", hidden = false),
            parse("""{"type":"link","href":"#n1","note":"The note.","hidden":false}"""),
        )
        assertEquals(
            FoliateEvent.Link("filepos:0000123", null, hidden = false),
            parse("""{"type":"link","href":"filepos:0000123","note":null,"hidden":false}"""),
        )
        assertNull(parse("""{"type":"link","href":"","note":null,"hidden":false}"""))
        assertNull(parse("""{"type":"link","href":"#n1","note":7,"hidden":false}"""))
        assertNull(parse("""{"type":"link","href":"#n1","note":"The note."}"""))
        assertNull(parse("""{"type":"link","href":"#n1","note":null,"hidden":false,"extra":1}"""))
    }

    @Test fun `tapped highlights are named by an id of the right shape only`() {
        assertEquals(
            FoliateEvent.MarkTapped("0f8b6c1e-1234-4a5b-9c3d-aaaabbbbcccc"),
            parse("""{"type":"mark-tap","id":"0f8b6c1e-1234-4a5b-9c3d-aaaabbbbcccc"}"""),
        )
        assertNull(parse("""{"type":"mark-tap","id":"x"}"""))
        assertNull(parse("""{"type":"mark-tap","id":"../../etc/passwd"}"""))
        assertNull(parse("""{"type":"mark-tap","id":"abcdefgh","x":1}"""))
        assertEquals(FoliateEvent.SelectionCleared, parse("""{"type":"selection-cleared"}"""))
        assertNull(parse("""{"type":"selection-cleared","text":"a"}"""))
    }

    private fun hit(
        cfiValue: String = cfi,
        chapter: String = "\"One\"",
    ) = """{"cfi":"$cfiValue","before":"the ","match":"cat","after":" sat","chapter":$chapter}"""

    @Test fun `search results are taken whole or not at all`() {
        val results = parse("""{"type":"search-results","request":2,"results":[${hit()},${hit(chapter = "null")}]}""")
        val hits = (results as FoliateEvent.SearchResults).hits
        assertEquals(2, results.request)
        assertEquals("cat", hits[0].match)
        assertEquals("One", hits[0].chapter)
        assertNull(hits[1].chapter)
        assertEquals(cfi, hits[0].target["cfi"]!!.jsonPrimitive.content)

        assertNull(parse("""{"type":"search-results","request":2,"results":[${hit()},${hit("nope")}]}"""))
        assertNull(parse("""{"type":"search-results","request":-1,"results":[]}"""))
        assertNull(parse("""{"type":"search-results","request":1.5,"results":[]}"""))
        assertNull(parse("""{"type":"search-results","request":1,"results":{}}"""))
        assertEquals(FoliateEvent.SearchDone(2, false), parse("""{"type":"search-done","request":2,"failed":false}"""))
        assertNull(parse("""{"type":"search-done","request":2}"""))
    }

    @Test fun `sentences to read have numbered names`() {
        val block = parse("""{"type":"tts-block","request":1,"sentences":[{"id":"0","text":"One."},{"id":"1","text":"Two."}]}""")
        assertEquals(listOf("One.", "Two."), (block as FoliateEvent.Sentences).sentences.map { it.text })
        assertNotNull(parse("""{"type":"tts-block","request":1,"sentences":[]}"""))
        assertNull(parse("""{"type":"tts-block","request":1,"sentences":[{"id":"a","text":"One."}]}"""))
        assertNull(parse("""{"type":"tts-block","request":1,"sentences":[{"id":"0","text":"One.","ssml":"<x/>"}]}"""))
    }

    @Test fun `the opened message takes a language only when it looks like one`() {
        fun opened(language: String) =
            parse("""{"type":"opened","title":"T","toc":[],"rtl":false,"fixedLayout":false,"language":$language}""") as FoliateEvent.Opened
        assertEquals("pt-BR", opened("\"pt-BR\"").language)
        assertNull(opened("\"<script>\"").language)
        assertNull(opened("null").language)
    }

    private fun argument(command: String): String {
        assertTrue(command, command.startsWith("window.moreader&&window.moreader."))
        return command.substringAfter('(').removeSuffix(");")
    }

    @Test fun `highlights go to the page as json it cannot be broken out of`() {
        val nasty = "\"); alert(1); (\" </script>  "

        fun mark(
            id: String,
            highlight: Boolean,
            cfiValue: String?,
        ) = ReaderMark(
            id,
            highlight,
            Json.parseToJsonElement(
                """{"href":"2","locations":{"progression":0.5${if (cfiValue == null) "" else ",\"cfi\":\"$cfiValue\""}},""" +
                    """"text":{"highlight":${Json.encodeToString(nasty)},"before":"a","after":"b"}}""",
            ) as JsonObject,
            HighlightColor.Green,
            null,
        )
        val command =
            FoliateCommands.setMarks(listOf(mark("with-cfi-1", true, cfi), mark("by-words-2", true, null), mark("a-bookmark", false, null)))
        val list = Json.parseToJsonElement(argument(command)) as JsonArray
        assertEquals("bookmarks are not drawn", 2, list.size)
        val first = list[0].jsonObject
        assertEquals("#7fd17f", first["color"]!!.jsonPrimitive.content)
        assertNull("a CFI is enough: no book text goes back", first["highlight"])
        assertEquals(
            nasty,
            list.jsonArray[1]
                .jsonObject["highlight"]!!
                .jsonPrimitive.content,
        )

        val search = argument(FoliateCommands.search(3, nasty))
        assertEquals(
            nasty,
            Json
                .parseToJsonElement(search)
                .jsonObject["query"]!!
                .jsonPrimitive.content,
        )
    }
}
