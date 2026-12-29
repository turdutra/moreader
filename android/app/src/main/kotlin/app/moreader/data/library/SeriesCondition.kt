package app.moreader.data.library

import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.add
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.jsonArray

/** The books of one series, in the server's filter language. */
fun seriesCondition(seriesId: Long): JsonObject = buildJsonObject { put("series", JsonPrimitive(seriesId)) }

/** The server filter of [this], narrowed to one series. */
fun LibraryFilter.ofSeries(seriesId: Long): JsonObject =
    buildJsonObject {
        put(
            "all",
            buildJsonArray {
                serverFilter()?.get("all")?.jsonArray?.forEach { add(it) }
                add(seriesCondition(seriesId))
            },
        )
    }
