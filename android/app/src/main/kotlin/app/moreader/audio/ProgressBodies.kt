package app.moreader.audio

import app.moreader.data.api.PutProgressRequestDto
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlin.math.roundToLong

/** The bodies of `PUT /items/{id}/progress` for the two kinds this app writes (ADR 0012 and the API docs). */
object ProgressBodies {
    /** Percent (0..100, two decimals) of [fraction]. */
    fun percentOf(fraction: Double): Double = if (fraction.isFinite()) (fraction.coerceIn(0.0, 1.0) * 10000).roundToLong() / 100.0 else 0.0

    /** Audio: `{file_id, position_s, offset_s, total_s}`, `position_s` counted over the whole book. */
    fun audio(
        fileId: Long,
        positionS: Double,
        offsetS: Double,
        totalS: Double?,
        finished: Boolean,
        nowS: Long,
    ): PutProgressRequestDto {
        val total = totalS?.takeIf { it.isFinite() && it > 0 }
        val position = if (finished && total != null) total else positionS.coerceAtLeast(0.0)
        val locator =
            buildMap<String, kotlinx.serialization.json.JsonElement> {
                put("file_id", JsonPrimitive(fileId))
                put("position_s", JsonPrimitive(position))
                put("offset_s", JsonPrimitive(offsetS.coerceAtLeast(0.0)))
                if (total != null) put("total_s", JsonPrimitive(total))
            }
        return PutProgressRequestDto(
            locator = JsonObject(locator),
            percent = if (finished) {
                100.0
            } else if (total != null) {
                percentOf(position / total)
            } else {
                0.0
            },
            updatedAt = nowS,
            positionS = position,
        )
    }

    /**
     * Comic: `{type:"comic", page (1-based), pages}`. [fraction] is how far that is among the pages that are not hidden
     * (ADR 0039 slice 13); without it, page / pages.
     */
    fun comic(
        page: Int,
        pages: Int,
        nowS: Long,
        fraction: Double = if (pages > 0) page.toDouble() / pages else 0.0,
    ): PutProgressRequestDto {
        val locator =
            JsonObject(
                mapOf(
                    "type" to JsonPrimitive("comic"),
                    "page" to JsonPrimitive(page),
                    "pages" to JsonPrimitive(pages),
                ),
            )
        return PutProgressRequestDto(locator, percentOf(fraction), nowS)
    }
}
