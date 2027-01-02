package app.moreader.data.db

import androidx.room.ColumnInfo
import androidx.room.Entity
import androidx.room.ForeignKey
import androidx.room.Index
import androidx.room.PrimaryKey
import kotlinx.serialization.Serializable

@Entity(tableName = "servers", indices = [Index(value = ["url"], unique = true)])
data class ServerEntity(
    @PrimaryKey(autoGenerate = true) val id: Long = 0,
    /** Canonical base URL, with trailing slash. */
    val url: String,
    val name: String,
    val version: String,
    /** The user confirmed plain http:// for this host and port. */
    val allowCleartext: Boolean,
    val addedAt: Long,
    val lastUsedAt: Long,
)

/** The signed-in user of a server. The token itself is in the [app.moreader.data.auth.TokenStore]. */
@Entity(
    tableName = "sessions",
    foreignKeys = [
        ForeignKey(
            entity = ServerEntity::class,
            parentColumns = ["id"],
            childColumns = ["serverId"],
            onDelete = ForeignKey.CASCADE,
        ),
    ],
)
data class SessionEntity(
    @PrimaryKey val serverId: Long,
    val userId: Long,
    val username: String,
    val role: String,
    val deviceName: String,
    val signedInAt: Long,
)

/** A work as the list shows it. Ordered and searched locally when the server cannot be reached. */
@Entity(tableName = "works", primaryKeys = ["serverId", "id"], indices = [Index("serverId", "sortTitle")])
data class WorkEntity(
    val serverId: Long,
    val id: Long,
    val title: String,
    val subtitle: String?,
    /** JSON array of contributors. */
    val contributorsJson: String,
    /** Server-relative path (`/api/v1/works/1/cover`), resolved against the server URL on use. */
    val coverPath: String?,
    /** `,epub,pdf,`: commas on both sides so a kind can be matched with a plain substring. */
    val kinds: String,
    val missing: Boolean,
    val ratingHalfStars: Int?,
    val readStatus: String?,
    val seriesId: Long?,
    val seriesName: String?,
    val seriesIndex: Double?,
    val sortTitle: String,
    /** Lower-cased title, subtitle and credited names, for the offline search. */
    val searchText: String,
    val cachedAt: Long,
    /** Comics (database version 2): the volume and chapter this work is. */
    val volumeNumber: Double? = null,
    val chapterNumber: Double? = null,
    /**
     * `,1,2,`: the libraries the work is in, as far as this user may use them; empty when not known (database
     * version 6). What "My libraries" is applied with offline.
     */
    @ColumnInfo(defaultValue = "") val libraryIds: String = "",
    /** `,fantasy,classics,` (database version 12); null when not known (an older server's list). */
    val genres: String? = null,
    /** A language code (database version 12); null when the book has none or it is not known. */
    val language: String? = null,
    /** Waits for someone to identify it (database version 12). */
    @ColumnInfo(defaultValue = "0") val needsReview: Boolean = false,
    /** What the Library sorts by besides the title (database version 12); unix seconds, null when not known. */
    val addedAt: Long? = null,
    val lastReadAt: Long? = null,
    val publishedYear: Int? = null,
    /** The first author as the server files it; null when not known. */
    val authorSort: String? = null,
)

/** The fields only the detail call returns. */
@Entity(tableName = "work_details", primaryKeys = ["serverId", "workId"])
data class WorkDetailEntity(
    val serverId: Long,
    val workId: Long,
    val description: String?,
    val isbn: String?,
    val asin: String?,
    val language: String?,
    val publishedYear: Int?,
    val cachedAt: Long,
    /** `ltr`, `rtl` or `webtoon` (database version 2). */
    val readingDirection: String? = null,
    val ageRating: String? = null,
    /** JSON arrays of strings. */
    @ColumnInfo(defaultValue = "[]") val genresJson: String = "[]",
    @ColumnInfo(defaultValue = "[]") val tagsJson: String = "[]",
    /** Where the work is in metadata matching (database version 5); `needs_review` is shown to who may identify. */
    val matchState: String? = null,
    /** May this user identify the book (database version 7, ADR 0022)? Kept so the menu knows offline too. */
    @ColumnInfo(defaultValue = "0") val canIdentify: Boolean = false,
    /** Who last identified it, and when (unix seconds); the server tells admins only. */
    val identifiedBy: String? = null,
    val identifiedAt: Long? = null,
)

@Entity(tableName = "items", primaryKeys = ["serverId", "id"], indices = [Index("serverId", "workId")])
data class ItemEntity(
    val serverId: Long,
    val id: Long,
    val workId: Long,
    val libraryId: Long,
    val kind: String,
    val filesCount: Int,
    val missing: Boolean,
    val addedAt: Long,
    val durationSeconds: Double?,
    val pages: Int?,
)

@Entity(tableName = "continue_entries", primaryKeys = ["serverId", "itemId"])
data class ContinueEntity(
    val serverId: Long,
    val itemId: Long,
    val workId: Long,
    val kind: String,
    val title: String,
    val subtitle: String?,
    val contributorsJson: String,
    val coverPath: String?,
    val percent: Double,
    val positionSeconds: Double?,
    val durationSeconds: Double?,
    val updatedAt: Long,
    /** Position in the server's answer (most recently read first). */
    val ord: Int,
    @ColumnInfo(defaultValue = "0") val isNext: Boolean = false,
    val otherItemId: Long? = null,
    val otherKind: String? = null,
)

/**
 * Work that has to reach the server and must survive the app being killed or the phone being offline
 * (phase 7's outbox). One row is one request, described by [kind] and a JSON [payloadJson] the handler of that
 * kind understands; today only `listening` (audiobook listening time). Rows belong to one login
 * ([serverId], [userId]): they are sent with that login's token only, and removed when it ends.
 */
@Entity(
    tableName = "outbox",
    indices = [Index(value = ["server_id", "next_attempt_at"])],
)
data class OutboxEntity(
    @PrimaryKey(autoGenerate = true) val id: Long = 0,
    @ColumnInfo(name = "server_id") val serverId: Long,
    @ColumnInfo(name = "user_id") val userId: Long,
    val kind: String,
    @ColumnInfo(name = "payload_json") val payloadJson: String,
    /** Unix milliseconds. */
    @ColumnInfo(name = "created_at") val createdAt: Long,
    val attempts: Int = 0,
    /** Unix milliseconds: not sent before this (exponential backoff after a failure). */
    @ColumnInfo(name = "next_attempt_at") val nextAttemptAt: Long = 0,
    /**
     * Database version 4: rows with the same key (and login) replace each other, because only the latest
     * counts (a position, a review, a folder's order); null for rows that all must go out (listening time).
     */
    @ColumnInfo(name = "dedupe_key") val dedupeKey: String? = null,
    /** Database version 15: when the server first answered that it could not take this row (Unix milliseconds). */
    @ColumnInfo(name = "first_failed_at") val firstFailedAt: Long? = null,
)

// ---- Database version 4 (phase 7): what the UI needs offline, mirrored from the server (ADR 0015). ----
// Only the signed-in user's data is in these tables (sign-out wipes them). Every row carries `updatedAt` and a
// `deleted` tombstone flag: a change that arrives from the server wins only when it is not older than the local row
// (last write wins), and a deletion that has not reached the server yet is not undone by an older server row.

/** Where the user is in one item: the Readium locator for books, `{type:comic,page,pages}`, `{position_s,...}` for audio. */
@Serializable
@Entity(tableName = "progress", primaryKeys = ["serverId", "itemId"])
data class ProgressEntity(
    val serverId: Long,
    val itemId: Long,
    val locatorJson: String,
    val percent: Double,
    val positionS: Double?,
    /** The reader's time of this position (unix seconds): the newer one wins, here and on the server. */
    val updatedAt: Long,
    /** When the server stored it (0 while only local). */
    val changedAt: Long,
    val deviceId: Long?,
)

@Serializable
@Entity(tableName = "reads", primaryKeys = ["serverId", "id"], indices = [Index("serverId", "workId")])
data class ReadEntity(
    val serverId: Long,
    /** The server's id; negative while the read exists only on this device (replaced when the server answers). */
    val id: Long,
    val workId: Long,
    val status: String,
    val startedOn: String?,
    val finishedOn: String?,
    val formatHint: String?,
    val createdAt: Long,
    val updatedAt: Long,
    val deleted: Boolean,
    /** Database version 9: `month` or `unknown` for a read with an inexact date; null means the day is known. */
    val datePrecision: String? = null,
)

/** The signed-in user's own review of a work (rating and text). */
@Serializable
@Entity(tableName = "reviews", primaryKeys = ["serverId", "workId"])
data class ReviewEntity(
    val serverId: Long,
    val workId: Long,
    val ratingHalfStars: Int?,
    val body: String,
    val isPrivate: Boolean,
    val createdAt: Long,
    val updatedAt: Long,
    val deleted: Boolean,
)

/** A folder of the user (ADR 0014): a tree, optionally a reading list or a smart folder. */
@Serializable
@Entity(tableName = "collections", primaryKeys = ["serverId", "id"])
data class CollectionEntity(
    val serverId: Long,
    /** The server's id; negative while the folder exists only on this device. */
    val id: Long,
    val parentId: Long?,
    val name: String,
    val description: String?,
    /** `folder` or `smart`. */
    val kind: String,
    val ordered: Boolean,
    /** `private` or `shared`. */
    val visibility: String,
    val filterJson: String?,
    val coverWorkId: Long?,
    val position: Long,
    val createdAt: Long,
    val updatedAt: Long,
    val deleted: Boolean,
)

@Serializable
@Entity(tableName = "collection_works", primaryKeys = ["serverId", "collectionId", "workId"], indices = [Index("serverId", "workId")])
data class CollectionWorkEntity(
    val serverId: Long,
    val collectionId: Long,
    val workId: Long,
    val position: Long,
    val addedAt: Long,
    val updatedAt: Long,
    val deleted: Boolean,
)

@Serializable
@Entity(tableName = "hidden_works", primaryKeys = ["serverId", "workId"])
data class HiddenWorkEntity(
    val serverId: Long,
    val workId: Long,
    val createdAt: Long,
    val updatedAt: Long,
    val deleted: Boolean,
)

/** A highlight or bookmark (comic page, place in an ebook, time of an audiobook). The id is a UUID chosen by the client. */
@Serializable
@Entity(tableName = "annotations", primaryKeys = ["serverId", "id"], indices = [Index("serverId", "itemId")])
data class AnnotationEntity(
    val serverId: Long,
    val id: String,
    val itemId: Long,
    val kind: String,
    val locatorJson: String,
    val page: Int?,
    val note: String?,
    val color: String?,
    val createdAt: Long,
    val updatedAt: Long,
    val deleted: Boolean,
)

/** Where the next pull starts: the `server_time` of the last answer of each feed. */
@Entity(tableName = "sync_state", primaryKeys = ["serverId", "userId"])
data class SyncStateEntity(
    val serverId: Long,
    val userId: Long,
    val changesSince: Long,
    val progressSince: Long,
    /** Unix milliseconds of the last successful pull (0 = never). */
    val lastSyncAt: Long,
)

/**
 * An item kept on this device for offline use. The files live in `filesDir/downloads/<serverId>/<userId>/<itemId>/`
 * and the row is the bookkeeping: what, how far, and the state. Per user: another account on the same device
 * neither sees nor reads them.
 */
@Entity(tableName = "downloads", primaryKeys = ["serverId", "userId", "itemId"], indices = [Index("serverId", "userId", "state")])
data class DownloadEntity(
    val serverId: Long,
    val userId: Long,
    val itemId: Long,
    val workId: Long,
    val kind: String,
    val title: String,
    val subtitle: String?,
    /** Server-relative cover path, resolved against the server URL on use. */
    val coverPath: String?,
    /** `queued`, `running`, `complete` or `failed` ([app.moreader.data.download.DownloadState]). */
    val state: String,
    /** Bytes on disk so far. */
    val bytes: Long,
    /** Bytes expected (the sum of the files' sizes; for comics an estimate until the pages are all there), 0 = unknown. */
    val totalBytes: Long,
    /** Comics: the width the pages were fetched at (0 = the original). */
    val pageWidth: Int,
    val error: String?,
    val createdAt: Long,
    val completedAt: Long,
    /** Version 7 from here on. The request for several items this one belongs to (0 = asked for on its own). */
    @ColumnInfo(defaultValue = "0") val batchId: Long = 0,
    /** Its place in that request, in reading order. */
    @ColumnInfo(defaultValue = "0") val queuePos: Int = 0,
    /** Who runs it while unfinished ([app.moreader.data.download.DownloadRunner]): the one owner of the item. */
    @ColumnInfo(defaultValue = "'work'") val runner: String = "work",
    /** When a reader or the player last opened it (milliseconds), 0 = never. */
    @ColumnInfo(defaultValue = "0") val openedAt: Long = 0,
    /** The user asked to remove it while it was open: it goes when it is closed. */
    @ColumnInfo(defaultValue = "0") val removeWhenClosed: Boolean = false,
)

// ---- Database version 5: the libraries the user chose not to see (ADR 0014, "My libraries"). ----

/** A library the user unticked. The server sends the whole list with every pull, so there are no tombstones. */
@Entity(tableName = "hidden_libraries", primaryKeys = ["serverId", "libraryId"])
data class HiddenLibraryEntity(
    val serverId: Long,
    val libraryId: Long,
)

/** A library the user may use, for the settings screen (also offline). */
@Entity(tableName = "libraries", primaryKeys = ["serverId", "id"])
data class LibraryEntity(
    val serverId: Long,
    val id: Long,
    val name: String,
    val workCount: Long,
)

// ---- Database version 10: the Journal and clippings (ADR 0023). ----

/** A quote, region, page or audiobook moment the user kept. The id is a UUID chosen by whoever made it. */
@Serializable
@Entity(tableName = "clippings", primaryKeys = ["serverId", "id"], indices = [Index("serverId", "workId")])
data class ClippingEntity(
    val serverId: Long,
    val id: String,
    val workId: Long,
    /** Null once the file was purged: the text stays, with nothing to open. */
    val itemId: Long?,
    val itemKind: String?,
    /** `quote`, `region`, `page` or `moment`. */
    val kind: String,
    val quote: String?,
    val note: String?,
    val locatorJson: String?,
    /** 0 for the first page. */
    val pageIndex: Long?,
    val rectX: Double?,
    val rectY: Double?,
    val rectW: Double?,
    val rectH: Double?,
    val positionS: Double?,
    val spanS: Double?,
    val sourceHighlightId: String?,
    val createdAt: Long,
    val updatedAt: Long,
    val deleted: Boolean,
)

/** The books the Journal names, also those never browsed on this phone (so the timeline reads offline). */
@Entity(tableName = "journal_works", primaryKeys = ["serverId", "workId"])
data class JournalWorkEntity(
    val serverId: Long,
    val workId: Long,
    val title: String,
    /** JSON array of the names credited. */
    val authorsJson: String,
    /** Server-relative cover path. */
    val coverPath: String?,
    /** The book's files are gone from the server: it has no book page. */
    @ColumnInfo(defaultValue = "0") val gone: Boolean = false,
    /** Its series (database version 13), for the clippings of a whole series, offline too. */
    val seriesId: Long? = null,
    val seriesName: String? = null,
    val seriesIndex: Double? = null,
    val volumeNumber: Double? = null,
    val chapterNumber: Double? = null,
    /** Whether it is a comic; null while the series and this are not known. */
    val comic: Boolean? = null,
)

/** An answer of the server the Journal shows again offline: the stats strip and the charts of a year. */
@Entity(tableName = "journal_cache", primaryKeys = ["serverId", "key"])
data class JournalCacheEntity(
    val serverId: Long,
    val key: String,
    val json: String,
    val fetchedAt: Long,
)

// ---- Database version 9: books added from this phone (ADR 0024). ----

/**
 * A book copied from the phone into `filesDir/phone/<id>/`. Not tied to a server or a user: it stays through sign-out.
 * The readers know it by the item id `-id` ([app.moreader.data.phone.PhoneIds]).
 */
@Entity(tableName = "phone_books")
data class PhoneBookEntity(
    @PrimaryKey(autoGenerate = true) val id: Long = 0,
    /** An `ItemKind` wire value. */
    val kind: String,
    val title: String,
    /** "" when the file does not say. */
    val author: String,
    /** Bytes on disk. */
    val bytes: Long,
    /** The server's content fingerprint (ADR 0004) of each file, in play order, one per line. */
    val fingerprints: String,
    val addedAt: Long,
    @ColumnInfo(defaultValue = "0") val openedAt: Long = 0,
    /** The user marked it as finished. */
    @ColumnInfo(defaultValue = "0") val finished: Boolean = false,
    /** Removal was asked for while it was open: it goes when it is closed. */
    @ColumnInfo(defaultValue = "0") val removeWhenClosed: Boolean = false,
    /** Still to be looked up on the server (only when the user lets new books be checked). */
    @ColumnInfo(defaultValue = "0") val checkServer: Boolean = false,
    /**
     * Who added it (0 = nobody was signed in): only this server and user are asked about it on their own, and only
     * theirs is the pending check.
     */
    @ColumnInfo(defaultValue = "0") val ownerServerId: Long = 0,
    @ColumnInfo(defaultValue = "0") val ownerUserId: Long = 0,
    /** When the user marked it as finished (milliseconds), 0 = not finished. */
    @ColumnInfo(defaultValue = "0") val finishedAt: Long = 0,
    /**
     * Set when a link to the server's copy has made its download (the item of that server): until the phone book is
     * erased the Library shows the server's book, not this one too (0 = not linked).
     */
    @ColumnInfo(defaultValue = "0") val linkedServerId: Long = 0,
    @ColumnInfo(defaultValue = "0") val linkedItemId: Long = 0,
    /**
     * Set when the book was a download and its item was deleted from the server (ADR 0030): that item, of
     * [ownerServerId]. It is linked back when the server has it again (0 = not such a book).
     */
    @ColumnInfo(defaultValue = "0") val originItemId: Long = 0,
)
