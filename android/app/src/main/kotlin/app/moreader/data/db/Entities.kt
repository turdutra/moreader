package app.moreader.data.db

import androidx.room.ColumnInfo
import androidx.room.Entity
import androidx.room.ForeignKey
import androidx.room.Index
import androidx.room.PrimaryKey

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
)
