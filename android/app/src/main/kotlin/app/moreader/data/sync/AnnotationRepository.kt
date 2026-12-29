package app.moreader.data.sync

import app.moreader.data.api.ApiJson
import app.moreader.data.db.AnnotationEntity
import app.moreader.data.db.PersonalDao
import app.moreader.data.phone.PhoneIds
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.map
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.doubleOrNull
import kotlinx.serialization.json.longOrNull
import kotlinx.serialization.json.put
import java.util.UUID

/** One highlight or bookmark of the user in one item, as the screens see it. */
data class Mark(
    val id: String,
    /** [KIND_HIGHLIGHT] or [KIND_BOOKMARK]. */
    val kind: String,
    /** A Readium Locator (ebooks), `{type:audio,...}` or `{type:comic,...}`. */
    val locator: JsonObject,
    val color: String?,
    val note: String?,
    /** Unix seconds. */
    val createdAt: Long,
) {
    val isHighlight: Boolean get() = kind == KIND_HIGHLIGHT

    /** The time of an audiobook bookmark in seconds on the whole book, or null for other marks. */
    val audioSeconds: Double?
        get() =
            if ((locator["type"] as? JsonPrimitive)?.contentOrNull != AUDIO_TYPE) {
                null
            } else {
                (locator["position_s"] as? JsonPrimitive)?.doubleOrNull?.takeIf { it.isFinite() && it >= 0 }
            }

    /** The file an audiobook bookmark was made in (the server may use it to name the track). */
    val audioFileId: Long? get() = (locator["file_id"] as? JsonPrimitive)?.longOrNull

    companion object {
        const val KIND_HIGHLIGHT = "highlight"
        const val KIND_BOOKMARK = "bookmark"
        const val AUDIO_TYPE = "audio"
    }
}

/** Why a mark was not made: the server would refuse it (ADR 0020's limits). */
enum class MarkRefusal {
    /** The selected text is longer than the 4 KiB a highlight may hold. */
    TextTooLong,

    /** The locator is larger than 16 KiB. */
    LocatorTooLarge,

    /** The item has 5000 marks already. */
    TooMany,
}

/** The outcome of adding a mark: its id, or why it was refused. */
sealed interface MarkResult {
    data class Added(
        val id: String,
    ) : MarkResult

    data class Refused(
        val reason: MarkRefusal,
    ) : MarkResult
}

/**
 * Highlights and bookmarks of ebooks and audiobooks (ADR 0020), offline first like everything personal (ADR 0015):
 * Room is written at once, the outbox carries the change to the server and `/me/changes` brings the other devices'
 * marks back. Ids are UUIDs made here, so a retried create is harmless. Comic page bookmarks keep their own
 * [BookmarkRepository]: same table, older routes.
 */
class AnnotationRepository(
    private val personal: PersonalDao,
    private val writer: SyncWriter,
    private val clock: () -> Long = { System.currentTimeMillis() / 1000 },
    private val newId: () -> String = { UUID.randomUUID().toString() },
) {
    private val serverId get() = writer.serverId

    /** Whose rows an item's marks are: a book from the phone (ADR 0024) keeps its own, which are never sent. */
    private fun ownerOf(itemId: Long) = if (PhoneIds.isPhone(itemId)) PhoneIds.SERVER_ID else serverId

    /** The phone's first: a book that was a download keeps the ids the server item's rows have (ADR 0030). */
    private suspend fun rowOf(id: String): AnnotationEntity? =
        personal.annotation(PhoneIds.SERVER_ID, id) ?: personal.annotation(serverId, id)

    /** The marks of [itemId] that are not deleted, oldest first. */
    fun observe(
        itemId: Long,
    ): Flow<List<Mark>> = personal.observeAnnotations(ownerOf(itemId), itemId).map { rows -> rows.map { it.toMark() } }

    suspend fun list(itemId: Long): List<Mark> = personal.annotations(ownerOf(itemId), itemId).map { it.toMark() }

    suspend fun highlight(
        itemId: Long,
        locator: JsonObject,
        color: String,
        note: String? = null,
    ): MarkResult {
        val text = ((locator["text"] as? JsonObject)?.get("highlight") as? JsonPrimitive)?.contentOrNull
        if (text != null && text.toByteArray().size > MAX_TEXT_BYTES) return MarkResult.Refused(MarkRefusal.TextTooLong)
        return add(itemId, Mark.KIND_HIGHLIGHT, locator, color, note)
    }

    suspend fun bookmark(
        itemId: Long,
        locator: JsonObject,
        note: String? = null,
    ): MarkResult = add(itemId, Mark.KIND_BOOKMARK, locator, null, note)

    /** A bookmark at [positionS] seconds of an audiobook. */
    suspend fun audioBookmark(
        itemId: Long,
        positionS: Double,
        fileId: Long?,
        note: String? = null,
    ): MarkResult =
        bookmark(
            itemId,
            buildJsonObject {
                put("type", Mark.AUDIO_TYPE)
                put("position_s", positionS.coerceAtLeast(0.0))
                if (fileId != null && fileId > 0) put("file_id", fileId)
            },
            note,
        )

    private suspend fun add(
        itemId: Long,
        kind: String,
        locator: JsonObject,
        color: String?,
        note: String?,
    ): MarkResult {
        if (locator.toString().toByteArray().size > MAX_LOCATOR_BYTES) return MarkResult.Refused(MarkRefusal.LocatorTooLarge)
        if (personal.annotations(ownerOf(itemId), itemId).size >= MAX_PER_ITEM) return MarkResult.Refused(MarkRefusal.TooMany)
        val id = newId()
        val now = clock()
        val text = note.clean()
        val row = AnnotationEntity(ownerOf(itemId), id, itemId, kind, locator.toString(), null, text, color, now, now, deleted = false)
        if (PhoneIds.isPhone(itemId)) {
            personal.upsertAnnotation(row)
            return MarkResult.Added(id)
        }
        writer.together {
            personal.upsertAnnotation(row)
            writer.queue(
                OutboxKinds.ANNOTATION_CREATE,
                AnnotationCreateOp.serializer(),
                AnnotationCreateOp(itemId, id, kind, locator, color, text),
            )
        }
        return MarkResult.Added(id)
    }

    /** Changes the colour (null keeps it) and sets the note (blank or null removes it). */
    suspend fun edit(
        id: String,
        color: String?,
        note: String?,
    ): Unit = writer.together { rowOf(id)?.takeIf { !it.deleted }?.let { edited(it, color, note.clean()) } }

    private suspend fun edited(
        row: AnnotationEntity,
        color: String?,
        text: String?,
    ) {
        val newColor = color ?: row.color
        if (newColor == row.color && text == row.note) return
        personal.upsertAnnotation(row.copy(color = newColor, note = text, updatedAt = clock()))
        if (row.serverId == PhoneIds.SERVER_ID) return
        val fields =
            buildJsonObject {
                if (newColor != row.color && newColor != null) put("color", newColor)
                if (text != row.note) put("note", text?.let(::JsonPrimitive) ?: JsonNull)
            }
        writer.queue(OutboxKinds.ANNOTATION_UPDATE, AnnotationUpdateOp.serializer(), AnnotationUpdateOp(row.id, fields))
    }

    suspend fun remove(id: String): Unit =
        writer.together {
            rowOf(id)?.takeIf { !it.deleted }?.let { row ->
                personal.upsertAnnotation(row.copy(deleted = true, updatedAt = clock()))
                if (row.serverId != PhoneIds.SERVER_ID) {
                    writer.queue(OutboxKinds.ANNOTATION_DELETE, AnnotationIdOp.serializer(), AnnotationIdOp(id))
                }
            }
        }

    private fun String?.clean(): String? = this?.trim()?.takeIf { it.isNotEmpty() }?.truncateUtf8(MAX_NOTE_BYTES)

    private fun AnnotationEntity.toMark(): Mark {
        val parsed = runCatching { ApiJson.parseToJsonElement(locatorJson) as? JsonObject }.getOrNull()
        return Mark(id, kind, parsed ?: JsonObject(emptyMap()), color, note, createdAt)
    }

    companion object {
        const val MAX_TEXT_BYTES = 4 * 1024
        const val MAX_NOTE_BYTES = 10 * 1024
        const val MAX_LOCATOR_BYTES = 16 * 1024
        const val MAX_PER_ITEM = 5000
    }
}

/** The longest prefix that fits [maxBytes] of UTF-8, never cutting a character in half. */
internal fun String.truncateUtf8(maxBytes: Int): String {
    var bytes = 0
    var i = 0
    while (i < length) {
        val point = codePointAt(i)
        val size =
            when {
                point < 0x80 -> 1
                point < 0x800 -> 2
                point < 0x10000 -> 3
                else -> 4
            }
        if (bytes + size > maxBytes) break
        bytes += size
        i += Character.charCount(point)
    }
    return substring(0, i)
}
