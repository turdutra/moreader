package app.moreader.data.sync

import app.moreader.data.api.ApiJson
import app.moreader.data.db.AnnotationEntity
import app.moreader.data.db.ClippingEntity
import app.moreader.data.model.ClippingKind
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.intOrNull
import kotlinx.serialization.json.put

// Tells the server about stored marks and clippings of its items (the rows themselves are the caller's to store).

/** The locator of a stored row; null when it cannot be read. */
internal fun locatorOf(json: String?): JsonObject? =
    json?.let { runCatching { ApiJson.parseToJsonElement(it) as? JsonObject }.getOrNull() }

/** [mark] is new to the server. A comic's bookmark is made without its note, which follows. */
internal suspend fun SyncWriter.queueNewMark(
    mark: AnnotationEntity,
    locator: JsonObject,
) {
    val page = mark.page
    if (page != null) {
        val pages = (locator["pages"] as? JsonPrimitive)?.intOrNull ?: page
        queue(OutboxKinds.BOOKMARK_CREATE, BookmarkCreateOp.serializer(), BookmarkCreateOp(mark.itemId, mark.id, page, pages))
        if (mark.note != null) queueMarkText(mark)
    } else {
        queue(
            OutboxKinds.ANNOTATION_CREATE,
            AnnotationCreateOp.serializer(),
            AnnotationCreateOp(mark.itemId, mark.id, mark.kind, locator, mark.color, mark.note),
        )
    }
}

/** The note and colour of [mark], which the server has. */
internal suspend fun SyncWriter.queueMarkText(mark: AnnotationEntity) {
    val fields =
        buildJsonObject {
            put("note", mark.note)
            if (mark.page == null) mark.color?.let { put("color", it) }
        }
    if (mark.page != null) {
        queue(OutboxKinds.BOOKMARK_UPDATE, BookmarkUpdateOp.serializer(), BookmarkUpdateOp(mark.id, fields))
    } else {
        queue(OutboxKinds.ANNOTATION_UPDATE, AnnotationUpdateOp.serializer(), AnnotationUpdateOp(mark.id, fields))
    }
}

internal suspend fun SyncWriter.queueMarkRemoval(mark: AnnotationEntity) {
    if (mark.page != null) {
        queue(OutboxKinds.BOOKMARK_DELETE, BookmarkIdOp.serializer(), BookmarkIdOp(mark.id))
    } else {
        queue(OutboxKinds.ANNOTATION_DELETE, AnnotationIdOp.serializer(), AnnotationIdOp(mark.id))
    }
}

/** [clipping] is new to the server; one without an item, or of a kind this version does not know, cannot be sent. */
internal suspend fun SyncWriter.queueNewClipping(clipping: ClippingEntity) {
    queue(
        OutboxKinds.CLIPPING_CREATE,
        ClippingCreateOp.serializer(),
        ClippingCreateOp(
            itemId = clipping.itemId ?: return,
            id = clipping.id,
            kind = ClippingKind.entries.firstOrNull { it.wire == clipping.kind } ?: return,
            note = clipping.note,
            locator = locatorOf(clipping.locatorJson),
            pageIndex = clipping.pageIndex,
            rect = clipping.rectDto(),
            positionS = clipping.positionS,
            spanS = clipping.spanS,
            sourceHighlightId = clipping.sourceHighlightId,
        ),
    )
}

internal suspend fun SyncWriter.queueClippingNote(clipping: ClippingEntity) =
    queue(
        OutboxKinds.CLIPPING_UPDATE,
        ClippingUpdateOp.serializer(),
        ClippingUpdateOp(clipping.id, buildJsonObject { put("note", clipping.note) }),
    )

internal suspend fun SyncWriter.queueClippingRemoval(clipping: ClippingEntity) =
    queue(OutboxKinds.CLIPPING_DELETE, ClippingIdOp.serializer(), ClippingIdOp(clipping.id))
