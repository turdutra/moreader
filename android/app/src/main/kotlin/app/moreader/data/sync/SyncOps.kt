package app.moreader.data.sync

import app.moreader.data.api.ClippingRectDto
import app.moreader.data.model.ClippingKind
import app.moreader.data.model.ReadFormat
import app.moreader.data.model.ReadStatus
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonObject

/**
 * What the outbox carries (ADR 0015): the `kind` of a row names the operation, its JSON payload is one of the
 * classes below. Ids a user can create offline (folders, reads) are negative until the server answers; the row that
 * creates them lists the temporary id so that [app.moreader.data.outbox.Outbox.remap] can replace it in the rows that
 * come after.
 */
object OutboxKinds {
    const val PROGRESS_PUT = "progress_put"
    const val REVIEW_PUT = "review_put"
    const val REVIEW_DELETE = "review_delete"
    const val READ_CREATE = "read_create"
    const val READ_UPDATE = "read_update"
    const val READ_DELETE = "read_delete"
    const val HIDDEN_ADD = "hidden_add"
    const val HIDDEN_REMOVE = "hidden_remove"

    /** Many works at once (ADR 0028); the single ones above stay readable for rows already queued. */
    const val HIDDEN_ADD_BATCH = "hidden_add_batch"
    const val HIDDEN_REMOVE_BATCH = "hidden_remove_batch"

    /** The most ids one request takes. */
    const val BATCH_SIZE = 500
    const val COLLECTION_CREATE = "collection_create"
    const val COLLECTION_UPDATE = "collection_update"
    const val COLLECTION_DELETE = "collection_delete"
    const val COLLECTION_MOVE = "collection_move"
    const val COLLECTION_ORDER = "collection_order"
    const val COLLECTION_WORKS_ADD = "collection_works_add"
    const val COLLECTION_WORKS_REMOVE = "collection_works_remove"
    const val BOOKMARK_CREATE = "bookmark_create"
    const val BOOKMARK_UPDATE = "bookmark_update"
    const val BOOKMARK_DELETE = "bookmark_delete"

    // Reader 2 (ADR 0020): highlights, and bookmarks of ebooks and audiobooks (comic bookmarks keep their own kinds).
    const val ANNOTATION_CREATE = "annotation_create"
    const val ANNOTATION_UPDATE = "annotation_update"
    const val ANNOTATION_DELETE = "annotation_delete"

    // The Journal (ADR 0023). Clippings are their own lane of the queue ([app.moreader.data.outbox.OutboxGroup]).
    const val CLIPPING_CREATE = "clipping_create"
    const val CLIPPING_UPDATE = "clipping_update"
    const val CLIPPING_DELETE = "clipping_delete"

    /** "I read this before": the read of a month (or of unknown date) and its review. */
    const val JOURNAL_REVIEW = "journal_review"
    const val READING_GOAL_PUT = "reading_goal_put"

    /** The libraries the user unticked: the whole list, so only the latest row counts. */
    const val LIBRARIES_PUT = "libraries_put"

    /** A change of the account's settings (ADR 0025); sent in the order made. */
    const val SETTINGS_PATCH = "settings_patch"

    // The words that were looked up (ADR 0039).
    const val WORD_CREATE = "word_create"
    const val WORD_UPDATE = "word_update"
    const val WORD_DELETE = "word_delete"

    /** The payload fields that hold a folder id, and the one that holds a read id (what a temporary id is replaced in). */
    val COLLECTION_ID_FIELDS = setOf("collection_id", "parent_id")
    val READ_ID_FIELDS = setOf("read_id")
}

@Serializable
data class ProgressPutOp(
    @SerialName("item_id") val itemId: Long,
    val locator: JsonObject,
    val percent: Double,
    @SerialName("updated_at") val updatedAt: Long,
    @SerialName("position_s") val positionS: Double? = null,
)

@Serializable
data class ReviewPutOp(
    @SerialName("work_id") val workId: Long,
    val body: String,
    @SerialName("rating_half_stars") val ratingHalfStars: Long? = null,
)

/** A row about one work: `review_delete`, `hidden_add`, `hidden_remove`. */
@Serializable
data class WorkOp(
    @SerialName("work_id") val workId: Long,
)

/** `hidden_add_batch` and `hidden_remove_batch`: at most [OutboxKinds.BATCH_SIZE] works. */
@Serializable
data class WorksOp(
    @SerialName("work_ids") val workIds: List<Long>,
)

@Serializable
data class ReadCreateOp(
    @SerialName("read_id") val readId: Long,
    @SerialName("work_id") val workId: Long,
    val status: ReadStatus,
    @SerialName("started_on") val startedOn: String? = null,
    @SerialName("finished_on") val finishedOn: String? = null,
    @SerialName("format_hint") val formatHint: ReadFormat? = null,
)

@Serializable
data class ReadUpdateOp(
    @SerialName("read_id") val readId: Long,
    val fields: JsonObject,
)

@Serializable
data class ReadDeleteOp(
    @SerialName("read_id") val readId: Long,
)

@Serializable
data class CollectionCreateOp(
    @SerialName("collection_id") val collectionId: Long,
    val name: String,
    val description: String? = null,
    val kind: String = "folder",
    val ordered: Boolean = false,
    val visibility: String = "private",
    @SerialName("parent_id") val parentId: Long? = null,
    val filter: JsonObject? = null,
)

@Serializable
data class CollectionUpdateOp(
    @SerialName("collection_id") val collectionId: Long,
    val fields: JsonObject,
)

@Serializable
data class CollectionIdOp(
    @SerialName("collection_id") val collectionId: Long,
    /** A shelf is deleted (ADR 0036): the folders inside it move to the top first, and nothing else goes with it. */
    @SerialName("keep_inside") val keepInside: Boolean = false,
)

@Serializable
data class CollectionMoveOp(
    @SerialName("collection_id") val collectionId: Long,
    @SerialName("parent_id") val parentId: Long? = null,
)

/** `collection_order` and `collection_works_add`: a folder and a list of works. */
@Serializable
data class CollectionWorksOp(
    @SerialName("collection_id") val collectionId: Long,
    @SerialName("work_ids") val workIds: List<Long>,
)

@Serializable
data class CollectionWorkRemoveOp(
    @SerialName("collection_id") val collectionId: Long,
    @SerialName("work_id") val workId: Long,
)

@Serializable
data class BookmarkCreateOp(
    @SerialName("item_id") val itemId: Long,
    val id: String,
    val page: Int,
    val pages: Int,
    val note: String? = null,
    val color: String? = null,
)

@Serializable
data class BookmarkUpdateOp(
    val id: String,
    val fields: JsonObject,
)

@Serializable
data class BookmarkIdOp(
    val id: String,
)

@Serializable
data class AnnotationCreateOp(
    @SerialName("item_id") val itemId: Long,
    val id: String,
    val kind: String,
    val locator: JsonObject,
    val color: String? = null,
    val note: String? = null,
)

@Serializable
data class AnnotationUpdateOp(
    val id: String,
    val fields: JsonObject,
)

@Serializable
data class AnnotationIdOp(
    val id: String,
)

/** The fields of a `PATCH /me/settings`. */
@Serializable
data class SettingsPatchOp(
    val fields: JsonObject,
)

@Serializable
data class LibrariesPutOp(
    @SerialName("hidden_library_ids") val hiddenLibraryIds: List<Long>,
)

@Serializable
data class ClippingCreateOp(
    @SerialName("item_id") val itemId: Long,
    val id: String,
    val kind: ClippingKind,
    val note: String? = null,
    val locator: JsonObject? = null,
    @SerialName("page_index") val pageIndex: Long? = null,
    val rect: ClippingRectDto? = null,
    @SerialName("position_s") val positionS: Double? = null,
    @SerialName("span_s") val spanS: Double? = null,
    @SerialName("source_highlight_id") val sourceHighlightId: String? = null,
)

@Serializable
data class ClippingUpdateOp(
    val id: String,
    val fields: JsonObject,
)

@Serializable
data class ClippingIdOp(
    val id: String,
)

@Serializable
data class JournalReviewOp(
    /** The temporary (negative) id of the local read. */
    @SerialName("read_id") val readId: Long,
    @SerialName("work_id") val workId: Long,
    val body: String = "",
    @SerialName("rating_half_stars") val ratingHalfStars: Long? = null,
    val year: Long? = null,
    val month: Long? = null,
)

@Serializable
data class ReadingGoalOp(
    val year: Int,
    val books: Long? = null,
)

@Serializable
data class WordCreateOp(
    val id: String,
    val word: String,
    val language: String,
    val sentence: String? = null,
    @SerialName("item_id") val itemId: Long? = null,
    val locator: JsonObject? = null,
)

@Serializable
data class WordUpdateOp(
    val id: String,
    val known: Boolean,
)

@Serializable
data class WordIdOp(
    val id: String,
)
