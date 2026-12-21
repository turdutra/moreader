@file:OptIn(org.readium.r2.shared.ExperimentalReadiumApi::class)

package app.moreader.feature.reader.readium

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import app.moreader.feature.reader.BookFormat
import app.moreader.feature.reader.TestFiles
import app.moreader.feature.reader.marks.HighlightColor
import app.moreader.feature.reader.marks.ReaderMark
import app.moreader.feature.reader.marks.SearchState
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.readium.r2.shared.publication.Locator
import org.readium.r2.shared.util.Url
import org.readium.r2.shared.util.getOrElse
import org.readium.r2.shared.util.mediatype.MediaType
import org.robolectric.RobolectricTestRunner

/** Highlights and search of EPUBs against a real Readium publication. */
@RunWith(RobolectricTestRunner::class)
class ReadiumReader2Test {
    private val context: Context = ApplicationProvider.getApplicationContext()
    private lateinit var book: ReadiumBook

    @Before fun open() {
        book =
            runBlocking { ReadiumBook.open(context, TestFiles.resource("fixtures/mini.epub"), BookFormat.Epub) }
                .getOrElse { error("cannot open: ${it.message}") }
    }

    @After fun close() = book.close()

    private fun search(query: String): SearchState {
        var last = SearchState()
        runBlocking { searchBook(book, query) { last = it } }
        return last
    }

    @Test fun `the whole book is searched and each hit keeps its context and a way there`() {
        val found = search("chapter")
        assertFalse(found.running)
        assertFalse(found.failed)
        assertTrue("hits: ${found.hits.size}", found.hits.size >= 3)
        val hit = found.hits.first()
        assertTrue(hit.match, hit.match.equals("chapter", ignoreCase = true))
        assertTrue("context", hit.before.isNotEmpty() || hit.after.isNotEmpty())
        val locator = Locator.fromJSON(org.json.JSONObject(hit.target.toString()))!!
        assertEquals("chapter", locator.text.highlight!!.lowercase())
    }

    @Test fun `words that are not there give an empty list`() {
        val found = search("zyzzyva-not-in-the-book")
        assertTrue(found.hits.isEmpty())
        assertFalse(found.running)
        assertFalse(found.failed)
    }

    private fun selection() =
        Locator(
            href = Url("OEBPS/ch2.xhtml")!!,
            mediaType = MediaType.XHTML,
            title = "Chapter 2",
            locations = Locator.Locations(progression = 0.25, totalProgression = 0.4),
            text = Locator.Text(before = "x".repeat(200), highlight = "some words", after = "y".repeat(200)),
        )

    @Test fun `a selection is stored as the server and the web read it, and drawn again from that`() {
        val json = selection().toServerJson()
        assertEquals("OEBPS/ch2.xhtml", json["href"]!!.jsonPrimitive.content)
        val text = json["text"]!!.jsonObject
        assertEquals("some words", text["highlight"]!!.jsonPrimitive.content)
        assertEquals(64, text["before"]!!.jsonPrimitive.content.length)
        assertEquals(64, text["after"]!!.jsonPrimitive.content.length)

        val restored = runBlocking { markLocator(json, book.publication) }
        assertNotNull(restored)
        assertEquals("OEBPS/ch2.xhtml", restored!!.href.path)
        assertEquals("some words", restored.text.highlight)
        assertEquals(0.25, restored.locations.progression!!, 0.0)
    }

    @Test fun `only highlights of chapters in this file become decorations`() {
        fun mark(
            id: String,
            highlight: Boolean,
            href: String,
        ) = ReaderMark(
            id,
            highlight,
            Json.parseToJsonElement("""{"href":"$href","text":{"highlight":"words"}}""") as JsonObject,
            HighlightColor.Blue,
            null,
        )
        val drawn =
            runBlocking {
                decorations(
                    listOf(mark("one", true, "OEBPS/ch1.xhtml"), mark("two", false, "OEBPS/ch1.xhtml"), mark("gone", true, "no.xhtml")),
                    book,
                )
            }
        assertEquals(listOf("one"), drawn.map { it.id })
        assertNull(runBlocking { markLocator(JsonObject(emptyMap()), book.publication) })
    }
}
