package app.moreader.data.sync

import app.moreader.data.api.AnnotationChangeDto
import app.moreader.data.api.ApiJson
import app.moreader.data.api.BookmarkInfoDto
import app.moreader.data.api.ClippingChangeDto
import app.moreader.data.api.ClippingInfoDto
import app.moreader.data.api.ClippingRectDto
import app.moreader.data.api.CollectionChangeDto
import app.moreader.data.api.CollectionInfoDto
import app.moreader.data.api.CollectionWorkChangeDto
import app.moreader.data.api.HiddenChangeDto
import app.moreader.data.api.ProgressInfoDto
import app.moreader.data.api.ReadChangeDto
import app.moreader.data.api.ReadInfoDto
import app.moreader.data.api.ReviewChangeDto
import app.moreader.data.api.ReviewInfoDto
import app.moreader.data.db.AnnotationEntity
import app.moreader.data.db.ClippingEntity
import app.moreader.data.db.CollectionEntity
import app.moreader.data.db.CollectionWorkEntity
import app.moreader.data.db.HiddenWorkEntity
import app.moreader.data.db.ProgressEntity
import app.moreader.data.db.ReadEntity
import app.moreader.data.db.ReviewEntity
import kotlinx.serialization.json.JsonObject

/** Wire rows to the Room mirrors (ADR 0015). A tombstone keeps its row with `deleted = true`. */

internal fun ProgressInfoDto.toEntity(serverId: Long) =
    ProgressEntity(
        serverId = serverId,
        itemId = itemId,
        locatorJson = locator.toString(),
        percent = percent,
        positionS = positionS,
        updatedAt = updatedAt,
        changedAt = changedAt,
        deviceId = deviceId,
    )

internal fun ProgressEntity.toDto(): ProgressInfoDto =
    ProgressInfoDto(
        itemId = itemId,
        locator = ApiJson.parseToJsonElement(locatorJson) as? JsonObject ?: JsonObject(emptyMap()),
        percent = percent,
        updatedAt = updatedAt,
        changedAt = changedAt,
        deviceId = deviceId,
        positionS = positionS,
    )

internal fun ReviewChangeDto.toEntity(serverId: Long) =
    ReviewEntity(serverId, workId, ratingHalfStars?.toInt(), body, isPrivate = true, createdAt, updatedAt, deleted)

internal fun ReviewInfoDto.toEntity(serverId: Long) =
    ReviewEntity(serverId, workId, ratingHalfStars?.toInt(), body, isPrivate = true, createdAt, updatedAt, deleted = false)

internal fun ReadChangeDto.toEntity(serverId: Long) =
    ReadEntity(
        serverId,
        id,
        workId,
        status.wire,
        startedOn,
        finishedOn,
        formatHint?.wire,
        createdAt,
        updatedAt,
        deleted,
        datePrecision?.takeIf { it != "day" },
    )

internal fun ReadInfoDto.toEntity(serverId: Long) =
    ReadEntity(
        serverId,
        id,
        workId,
        status.wire,
        startedOn,
        finishedOn,
        formatHint?.wire,
        createdAt,
        updatedAt,
        deleted = false,
        datePrecision = datePrecision?.takeIf { it != "day" },
    )

internal fun CollectionChangeDto.toEntity(serverId: Long) =
    CollectionEntity(
        serverId,
        id,
        parentId,
        name,
        description,
        kind,
        ordered,
        visibility,
        filter?.toString(),
        coverWorkId,
        position,
        createdAt,
        updatedAt,
        deleted,
    )

internal fun CollectionInfoDto.toEntity(serverId: Long) =
    CollectionEntity(
        serverId,
        id,
        parentId,
        name,
        description,
        kind,
        ordered,
        visibility,
        filter?.toString(),
        coverWorkId,
        position,
        createdAt,
        updatedAt,
        deleted = false,
    )

internal fun CollectionWorkChangeDto.toEntity(serverId: Long) =
    CollectionWorkEntity(serverId, collectionId, workId, position, addedAt, updatedAt, deleted)

internal fun HiddenChangeDto.toEntity(serverId: Long) = HiddenWorkEntity(serverId, workId, createdAt, updatedAt, deleted)

internal fun AnnotationChangeDto.toEntity(serverId: Long) =
    AnnotationEntity(serverId, id, itemId, kind, locator.toString(), page?.toInt(), note, color, createdAt, updatedAt, deleted)

internal fun BookmarkInfoDto.toEntity(serverId: Long) =
    AnnotationEntity(serverId, id, itemId, kind, locator.toString(), page?.toInt(), note, color, createdAt, updatedAt, deleted = false)

internal fun ClippingChangeDto.toEntity(serverId: Long) =
    ClippingEntity(
        serverId = serverId,
        id = id,
        workId = workId,
        itemId = itemId,
        itemKind = itemKind?.wire,
        kind = kind.wire,
        quote = quote,
        note = note,
        locatorJson = locator?.toString(),
        pageIndex = pageIndex,
        rectX = rect?.x,
        rectY = rect?.y,
        rectW = rect?.w,
        rectH = rect?.h,
        positionS = positionS,
        spanS = spanS,
        sourceHighlightId = sourceHighlightId,
        createdAt = createdAt,
        updatedAt = updatedAt,
        deleted = deleted,
    )

internal fun ClippingInfoDto.toEntity(serverId: Long) =
    ClippingChangeDto(
        id = id,
        workId = workId,
        kind = kind,
        createdAt = createdAt,
        updatedAt = updatedAt,
        deleted = false,
        itemId = itemId,
        itemKind = itemKind,
        locator = locator,
        note = note,
        pageIndex = pageIndex,
        positionS = positionS,
        quote = quote,
        rect = rect,
        sourceHighlightId = sourceHighlightId,
        spanS = spanS,
    ).toEntity(serverId)

internal fun ClippingEntity.rectDto(): ClippingRectDto? {
    val x = rectX ?: return null
    val y = rectY ?: return null
    val w = rectW ?: return null
    val h = rectH ?: return null
    return ClippingRectDto(x, y, w, h)
}
