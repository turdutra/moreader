package app.moreader.data.outbox

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.longOrNull

/** Rewrites a temporary id in the JSON payload of an outbox row (see [Outbox.remap]). */
object IdRemap {
    /**
     * [json] with every number field named in [fields] (at the top level, or inside a `work_ids`-style array of the
     * same name) that equals [from] replaced by [to]; null when nothing changed or the payload is not an object.
     */
    fun apply(
        json: String,
        fields: Set<String>,
        from: Long,
        to: Long,
    ): String? {
        val root =
            try {
                Json.parseToJsonElement(json) as? JsonObject
            } catch (_: Exception) {
                null
            } ?: return null
        var changed = false

        fun fix(value: JsonElement): JsonElement =
            if (value is JsonPrimitive && value !is JsonNull && !value.isString && value.longOrNull == from) {
                changed = true
                JsonPrimitive(to)
            } else {
                value
            }
        val out =
            root.mapValues { (key, value) ->
                when {
                    key !in fields -> value
                    value is JsonArray -> JsonArray(value.map(::fix))
                    else -> fix(value)
                }
            }
        return if (changed) JsonObject(out).toString() else null
    }
}
