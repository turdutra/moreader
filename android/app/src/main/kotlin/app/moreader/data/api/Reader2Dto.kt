package app.moreader.data.api

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonObject

/*
 * Wire types of reader 2 (ADR 0020): highlights and bookmarks, and the dictionaries the app downloads. An annotation
 * comes back in the shape of a bookmark ([BookmarkInfoDto]): the same table of the server, the same fields.
 */

/** `POST /items/{id}/annotations`. [id] is a UUID made on the device, so a retried create is harmless. */
@Serializable
data class CreateAnnotationRequestDto(
    val id: String? = null,
    /** `highlight` or `bookmark`. */
    val kind: String,
    val locator: JsonObject,
    val color: String? = null,
    val note: String? = null,
)

/** One dictionary the server has built (`GET /dictionaries`). */
@Serializable
data class DictionaryInfoDto(
    /** The language of its words (`en`). */
    val lang: String,
    /** Bytes of the SQLite file. */
    val size: Long = 0,
    val entries: Long = 0,
    /** The languages it has translations into. */
    val targets: List<String> = emptyList(),
    /** Unix seconds. */
    @SerialName("built_at") val builtAt: Long = 0,
    /** The credit to show with its text (Wiktionary, CC BY-SA). */
    val attribution: String? = null,
)
