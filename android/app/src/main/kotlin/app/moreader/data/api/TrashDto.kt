package app.moreader.data.api

import app.moreader.data.model.ItemKind
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// The trash (ADR 0030): deleting books and getting them back. Admins only, online only.

@Serializable
data class DeleteItemsRequestDto(
    @SerialName("item_ids") val itemIds: List<Long>,
)

@Serializable
data class TrashedFileDto(
    val path: String,
    val size: Long,
)

@Serializable
data class TrashEntryDto(
    val id: Long,
    /** The title of the book when it was deleted. */
    val title: String,
    @SerialName("library_id") val libraryId: Long,
    val library: String,
    /** The library still allows it: the entry can be restored or deleted for good. */
    @SerialName("can_change") val canChange: Boolean,
    val files: List<TrashedFileDto>,
    val size: Long,
    @SerialName("deleted_at") val deletedAt: Long,
    @SerialName("expires_at") val expiresAt: Long,
    /** Null when that account is gone. */
    @SerialName("deleted_by") val deletedBy: String? = null,
    val kind: ItemKind? = null,
)

@Serializable
data class TrashListDto(
    val entries: List<TrashEntryDto>,
    @SerialName("total_size") val totalSize: Long,
)

@Serializable
data class RestoredEntryDto(
    /** Null when the item is not known any more: the next scan finds the files again. */
    @SerialName("work_id") val workId: Long? = null,
    @SerialName("item_id") val itemId: Long? = null,
)

@Serializable
data class EmptiedTrashDto(
    val deleted: Long,
    /** Entries that could not be deleted. */
    val kept: Long,
)

/** `POST /api/v1/items/deleted`: asked after a 404, at most 500 ids. */
@Serializable
data class DeletedItemsRequestDto(
    @SerialName("item_ids") val itemIds: List<Long>,
)

/** Those of them that were deleted: a copy of one may stay. */
@Serializable
data class DeletedItemsDto(
    @SerialName("item_ids") val itemIds: List<Long>,
)
