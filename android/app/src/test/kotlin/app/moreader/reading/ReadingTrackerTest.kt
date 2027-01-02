package app.moreader.reading

import app.moreader.data.reading.ReadingChunk
import app.moreader.data.reading.ReadingTracker
import app.moreader.data.reading.TrackedPage
import app.moreader.data.reading.medianPace
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.boolean
import kotlinx.serialization.json.double
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.long
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import java.io.File

/** The table is the web's (`web/src/lib/reading/tracker.table.json`): both trackers have the same rules. */
class ReadingTrackerTest {
    private val table: File =
        generateSequence(File("").absoluteFile) { it.parentFile }
            .map { File(it, "web/src/lib/reading/tracker.table.json") }
            .first { it.isFile }

    private fun JsonObject.int(name: String) = get(name)?.takeIf { it !is JsonNull }?.jsonPrimitive?.int

    @Test
    fun `the table of the web tracker holds here too`() {
        for (case in Json.parseToJsonElement(table.readText()).jsonArray.map { it.jsonObject }) {
            val name = case.getValue("name").jsonPrimitive.content
            val paces = mutableListOf<Double>()
            val tracker = ReadingTracker(newClientId = { "id" }, onSample = { paces += it })
            val sent = mutableListOf<List<Long?>>()
            for (e in case.getValue("events").jsonArray.map { it.jsonObject }) {
                val t = e.getValue("t").jsonPrimitive.long
                val now = (START + t) * 1000
                val chunk: ReadingChunk? =
                    when (e.getValue("do").jsonPrimitive.content) {
                        "shown" -> {
                            val window = e["window"]?.jsonArray?.map { it.jsonPrimitive.double }
                            val page =
                                TrackedPage(
                                    id = e.getValue("id").jsonPrimitive.content,
                                    words = e.int("words"),
                                    pages = e.int("pages") ?: 1,
                                    window = window?.let { it[0]..it[1] },
                                )
                            tracker.shown(now, page, e.getValue("turned").jsonPrimitive.boolean)
                        }

                        "leave" -> {
                            tracker.leave(now)
                        }

                        "hide" -> {
                            tracker.hide(now)
                        }

                        "unhide" -> {
                            null.also { tracker.unhide(now) }
                        }

                        "speak" -> {
                            tracker.speaking(now, e.getValue("on").jsonPrimitive.boolean)
                        }

                        else -> {
                            tracker.tick(now)
                        }
                    }
                chunk?.let { sent += listOf(t, it.startedAt - START, it.seconds.toLong(), it.words?.toLong()) }
            }
            val chunks =
                case.getValue("chunks").jsonArray.map { it.jsonObject }.map { c ->
                    listOf("at", "started_at", "seconds", "words").map { c.int(it)?.toLong() }
                }
            assertEquals(name, chunks, sent)
            assertEquals(name, case.getValue("samples").jsonArray.map { it.jsonPrimitive.double }, paces)
        }
    }

    @Test
    fun `the pace is the median from five pages on`() {
        assertNull(medianPace(listOf(1.0, 2.0, 3.0, 4.0)))
        assertEquals(3.0, medianPace(listOf(500.0, 2.0, 3.0, 4.0, 1.0))!!, 0.0)
        assertEquals(3.5, medianPace(listOf(1.0, 2.0, 3.0, 4.0, 5.0, 6.0))!!, 0.0)
    }

    private companion object {
        const val START = 1_700_000_000L
    }
}
