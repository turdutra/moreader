package app.moreader.feature.reader.speech

import app.moreader.feature.reader.speech.ClipQueue.Action
import app.moreader.feature.reader.speech.ClipQueue.Event
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/** The table the web client's queue is tested against too (fixtures/speech/clip-queue.json). */
class ClipQueueTest {
    private val table =
        listOf("../../../fixtures/speech/clip-queue.json", "../../fixtures/speech/clip-queue.json")
            .map(::File)
            .first { it.isFile }

    private fun event(written: JsonArray): Event {
        fun text() = written[1].jsonPrimitive.content
        return when (val name = written[0].jsonPrimitive.content) {
            "say" -> Event.Say(text(), written[2].jsonArray.map { it.jsonPrimitive.content })
            "ready" -> Event.Ready(text())
            "failed" -> Event.Failed(text())
            "ended" -> Event.Ended
            "stop" -> Event.Stop
            "close" -> Event.Close
            else -> error("unknown event $name")
        }
    }

    private fun written(action: Action): String =
        when (action) {
            is Action.Fetch -> "fetch:${action.text}"
            is Action.Abort -> "abort:${action.text}"
            is Action.Drop -> "drop:${action.text}"
            is Action.Play -> "play:${action.text}"
            is Action.GiveUp -> "giveup:${action.text}"
            Action.Halt -> "halt"
        }

    @Test
    fun everyCaseOfTheTable() {
        val cases = Json.parseToJsonElement(table.readText()).jsonArray
        assertTrue(cases.isNotEmpty())
        for (case in cases.map { it.jsonObject }) {
            val queue = ClipQueue()
            for (step in case.getValue("steps").jsonArray.map { it.jsonArray }) {
                assertEquals(
                    "${case.getValue("name")}: ${step[0]}",
                    step[1].jsonArray.map { it.jsonPrimitive.content },
                    queue.dispatch(event(step[0].jsonArray)).map(::written),
                )
            }
        }
    }
}
