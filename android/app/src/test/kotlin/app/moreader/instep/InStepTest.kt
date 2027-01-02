package app.moreader.instep

import app.moreader.data.api.ProgressInfoDto
import app.moreader.data.instep.InStepAnchor
import app.moreader.data.instep.InStepMap
import app.moreader.data.instep.InStepTitle
import app.moreader.data.instep.listeningOffer
import app.moreader.data.instep.readingOffer
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.boolean
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.double
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/** The conversions on the table the server and the web client are held to too, and the offers. */
class InStepTest {
    private val rows =
        Json
            .parseToJsonElement(
                listOf("../../fixtures", "../fixtures").map { File(it, "in-step.json") }.first { it.isFile }.readText(),
            ).jsonObject
            .getValue("maps")
            .jsonArray
            .map { it.jsonObject }

    private fun map(row: JsonObject) =
        InStepMap(
            anchors =
                row.getValue("anchors").jsonArray.map { it.jsonArray }.map {
                    InStepAnchor(it[0].jsonPrimitive.double, it[1].jsonPrimitive.int, it[2].jsonPrimitive.double)
                },
            chapters = row.getValue("chapters").jsonArray.map { it.jsonPrimitive.content },
            titles =
                row.getValue("titles").jsonArray.map { it.jsonObject }.map {
                    InStepTitle(it.getValue("seconds").jsonPrimitive.double, it.getValue("title").jsonPrimitive.content)
                },
        )

    @Test fun `the shared table of conversions`() {
        for (row in rows) {
            val name = row.getValue("name").jsonPrimitive.content
            val map = map(row)
            for (case in row.getValue("to_place").jsonArray.map { it.jsonArray }) {
                val seconds = case[0].jsonPrimitive.double
                val found = map.placeAt(seconds)
                if (case[1] is JsonNull) {
                    assertNull("$name: $seconds", found)
                } else {
                    assertEquals("$name: $seconds", map.chapters[case[1].jsonPrimitive.int], found?.href)
                    assertEquals("$name: $seconds", case[2].jsonPrimitive.double, found!!.progression, 1e-6)
                }
            }
            for (case in row.getValue("to_seconds").jsonArray.map { it.jsonArray }) {
                val href = case[0].jsonPrimitive.content
                val progression = case[1].jsonPrimitive.double
                val found = map.secondsOf(href, progression)
                val expected = case[2].jsonPrimitive.contentOrNull?.toDouble()
                if (expected == null) {
                    assertNull("$name: $href $progression", found)
                } else {
                    assertEquals("$name: $href $progression", expected, found!!, 1e-6)
                }
            }
            for (case in row.getValue("offer").jsonArray.map { it.jsonArray }) {
                val here = case[0].jsonPrimitive.double
                val there = case[1].jsonPrimitive.double
                assertEquals("$name: $here to $there", case[2].jsonPrimitive.boolean, map.worthOffering(here, there))
            }
        }
    }

    private fun row(
        updatedAt: Long,
        positionS: Double? = null,
        progression: Double? = null,
        percent: Double = 10.0,
    ) = ProgressInfoDto(
        itemId = 1,
        locator =
            buildJsonObject {
                if (progression != null) {
                    put("href", JsonPrimitive("OEBPS/ch 1.xhtml"))
                    put("locations", buildJsonObject { put("progression", progression) })
                }
            },
        percent = percent,
        positionS = positionS,
        updatedAt = updatedAt,
        changedAt = updatedAt,
    )

    @Test fun `the offers`() {
        val map = map(rows.first())
        val listened = map.readingOffer(null, row(100, progression = 0.1), row(200, positionS = 930.0))
        assertEquals("Chapter 2", listened?.title)
        assertEquals("OEBPS/ch2.xhtml", listened?.place?.href)
        // Older, finished, or near: nothing.
        assertNull(map.readingOffer(null, row(300, progression = 0.1), row(200, positionS = 930.0)))
        assertNull(map.readingOffer(null, row(100, progression = 0.1, percent = 100.0), row(200, positionS = 930.0)))
        assertNull(map.readingOffer(null, row(100, progression = 0.1), row(200, positionS = 100.0)))

        val read = map.listeningOffer(100.0, row(200, progression = 0.5), row(100, positionS = 100.0))
        assertEquals(330.0, read!!.seconds, 1e-6)
        assertNull(map.listeningOffer(300.0, row(200, progression = 0.5), row(100, positionS = 300.0)))
        assertNull(map.listeningOffer(100.0, null, row(100, positionS = 100.0)))
    }

    @Test fun `the chapter at a moment is the one of the place, in a few steps also with an anchor for each sentence`() {
        for (map in rows.map(::map)) {
            val from = map.anchors.first().seconds
            val to = map.anchors.last().seconds
            for (step in -5..205) {
                val seconds = from + (to - from) * step / 200
                assertEquals("$seconds s", map.placeAt(seconds)?.let { map.chapterOf(it.href) }, map.chapterAt(seconds))
            }
        }
        var steps = 0
        val many = List(20_000) { InStepAnchor(it * 2.5, it / 200, (it % 200) / 200.0) }
        val counted =
            object : AbstractList<InStepAnchor>() {
                override val size = many.size

                override fun get(index: Int) = many[index].also { steps++ }
            }
        val map = InStepMap(counted, List(100) { "c$it.xhtml" }, emptyList())
        assertEquals(1, map.chapterAt(200 * 2.5 + 1))
        assertEquals("c1.xhtml", map.placeAt(200 * 2.5 + 1)?.href)
        assertTrue("$steps steps", steps < 60)
    }
}
