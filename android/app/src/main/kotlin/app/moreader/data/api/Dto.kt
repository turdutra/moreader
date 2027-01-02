package app.moreader.data.api

import app.moreader.data.model.ContributorRole
import app.moreader.data.model.ItemKind
import app.moreader.data.model.ReadStatus
import app.moreader.data.model.ReadingDirection
import app.moreader.data.model.Role
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonObject

/*
 * Wire types of the REST API, written by hand against openapi.json (see android/README.md for why
 * there is no generator). ApiContractTest checks every type here against the schema it names in
 * [ApiSchemas]: unknown or missing properties, nullability and required-ness. Change the server,
 * run `just openapi`, and that test tells you what to change here.
 */

@Serializable
data class ServerInfoDto(
    val name: String,
    val version: String,
    @SerialName("setup_required") val setupRequired: Boolean,
    /** Absent from older servers. */
    val features: FeaturesDto? = null,
)

@Serializable
data class FeaturesDto(
    /** Books and series come in one list (ADR 0034). */
    @SerialName("library_entries") val libraryEntries: Boolean = false,
    /** Shelves and one filter (ADR 0036). */
    val shelves: Boolean = false,
    /** The list of looked-up words (ADR 0039). */
    val words: Boolean = false,
    /** Fonts of one's own (ADR 0039). */
    val fonts: Boolean = false,
    /** A reading history from Goodreads or StoryGraph can be imported (ADR 0039). */
    @SerialName("import") val imports: Boolean = false,
)

@Serializable
data class LoginRequestDto(
    val username: String,
    val password: String,
    @SerialName("device_name") val deviceName: String? = null,
)

@Serializable
data class UserInfoDto(
    val id: Long,
    val username: String,
    val role: Role,
)

@Serializable
data class LoginResponseDto(
    val token: String,
    val user: UserInfoDto,
)

/** `POST /api/v1/invite/check` (ADR 0021). The code travels in the body only. */
@Serializable
data class InviteCodeRequestDto(
    val code: String,
)

@Serializable
data class InviteCheckDto(
    @SerialName("expires_at") val expiresAt: Long,
)

@Serializable
data class RedeemInviteRequestDto(
    val code: String,
    val username: String,
    val password: String,
    @SerialName("device_name") val deviceName: String? = null,
)

@Serializable
data class ContributorDto(
    val id: Long,
    val name: String,
    val role: ContributorRole,
)

@Serializable
data class SeriesRefDto(
    val id: Long,
    val name: String,
    val index: Double? = null,
)

@Serializable
data class WorkSummaryDto(
    val id: Long,
    val title: String,
    val authors: List<ContributorDto>,
    val kinds: List<ItemKind>,
    val missing: Boolean,
    val subtitle: String? = null,
    @SerialName("cover_url") val coverUrl: String? = null,
    @SerialName("my_rating_half_stars") val myRatingHalfStars: Long? = null,
    @SerialName("my_read_status") val myReadStatus: ReadStatus? = null,
    val series: SeriesRefDto? = null,
    @SerialName("volume_number") val volumeNumber: Double? = null,
    @SerialName("chapter_number") val chapterNumber: Double? = null,
    val hidden: Boolean = false,
    /** The libraries holding an item of the work that this user may access. */
    @SerialName("library_ids") val libraryIds: List<Long> = emptyList(),
    /** Null: an older server, which does not say. */
    val genres: List<String>? = null,
    val language: String? = null,
    @SerialName("needs_review") val needsReview: Boolean = false,
    /** Null from an older server. */
    @SerialName("added_at") val addedAt: Long? = null,
    @SerialName("last_read_at") val lastReadAt: Long? = null,
    /** The first author's name as the server files it ("Miller, Madeline"). */
    @SerialName("author_sort") val authorSort: String? = null,
    @SerialName("published_year") val publishedYear: Long? = null,
)

@Serializable
data class WorkPageDto(
    val total: Long,
    val limit: Long,
    val offset: Long,
    val items: List<WorkSummaryDto>,
)

@Serializable
data class ItemInfoDto(
    val id: Long,
    @SerialName("library_id") val libraryId: Long,
    val kind: ItemKind,
    @SerialName("files_count") val filesCount: Long,
    val missing: Boolean,
    @SerialName("added_at") val addedAt: Long,
    @SerialName("duration_s") val durationS: Double? = null,
    val pages: Long? = null,
    /** May this user delete it (ADR 0030)? False from older servers. */
    val deletable: Boolean = false,
)

@Serializable
data class WorkDetailDto(
    val id: Long,
    val title: String,
    val authors: List<ContributorDto>,
    val items: List<ItemInfoDto>,
    @SerialName("locked_fields") val lockedFields: List<String>,
    @SerialName("created_at") val createdAt: Long,
    @SerialName("updated_at") val updatedAt: Long,
    val subtitle: String? = null,
    val description: String? = null,
    val asin: String? = null,
    val isbn: String? = null,
    val language: String? = null,
    @SerialName("cover_url") val coverUrl: String? = null,
    @SerialName("my_rating_half_stars") val myRatingHalfStars: Long? = null,
    @SerialName("my_read_status") val myReadStatus: ReadStatus? = null,
    @SerialName("published_year") val publishedYear: Long? = null,
    val series: SeriesRefDto? = null,
    @SerialName("volume_number") val volumeNumber: Double? = null,
    @SerialName("chapter_number") val chapterNumber: Double? = null,
    @SerialName("reading_direction") val readingDirection: ReadingDirection? = null,
    @SerialName("age_rating") val ageRating: String? = null,
    val genres: List<String> = emptyList(),
    val tags: List<String> = emptyList(),
    val hidden: Boolean = false,
    @SerialName("match_state") val matchState: String? = null,
    /** May this user identify the book (ADR 0022)? */
    @SerialName("can_identify") val canIdentify: Boolean = false,
    /** Who last identified it and when; admins only. */
    @SerialName("identified_by") val identifiedBy: String? = null,
    @SerialName("identified_at") val identifiedAt: Long? = null,
    /** Where the description comes from, to be credited (ADR 0029). */
    val source: SourceInfoDto? = null,
    /** The libraries holding an item of the work that this user may access. */
    @SerialName("library_ids") val libraryIds: List<Long> = emptyList(),
)

@Serializable
data class ContinueEntryDto(
    @SerialName("item_id") val itemId: Long,
    @SerialName("work_id") val workId: Long,
    val kind: ItemKind,
    val title: String,
    val authors: List<ContributorDto>,
    val percent: Double,
    @SerialName("updated_at") val updatedAt: Long,
    val subtitle: String? = null,
    @SerialName("cover_url") val coverUrl: String? = null,
    @SerialName("duration_s") val durationS: Double? = null,
    @SerialName("position_s") val positionS: Double? = null,
    /** To be opened at its beginning: the volume before it was finished (at [updatedAt]). Older servers do not say it. */
    val next: Boolean = false,
    val other: ContinueOtherDto? = null,
)

/** The other format of a book of the Continue row, when it was used lately too. */
@Serializable
data class ContinueOtherDto(
    @SerialName("item_id") val itemId: Long,
    val kind: ItemKind,
    val percent: Double,
    @SerialName("updated_at") val updatedAt: Long,
    @SerialName("position_s") val positionS: Double? = null,
)

@Serializable
data class ErrorBodyDto(
    val error: String,
    val message: String,
)

/** An item with its work's title, credits and cover (`GET /items/{id}`): what the player shows. */
@Serializable
data class ItemDetailDto(
    val id: Long,
    @SerialName("work_id") val workId: Long,
    @SerialName("work_title") val workTitle: String,
    val authors: List<ContributorDto>,
    @SerialName("library_id") val libraryId: Long,
    val kind: ItemKind,
    @SerialName("files_count") val filesCount: Long,
    val missing: Boolean,
    @SerialName("cover_url") val coverUrl: String? = null,
    @SerialName("duration_s") val durationS: Double? = null,
    val pages: Long? = null,
)

/** The file of the library with the content fingerprint that was asked for, and its item (ADR 0024). */
@Serializable
data class FingerprintMatchDto(
    @SerialName("file_id") val fileId: Long,
    /** The size of the server's file (an MP3 with other tags has the same fingerprint and another size). */
    @SerialName("file_size") val fileSize: Long,
    val item: ItemDetailDto,
)

@Serializable
data class ChapterDto(
    val position: Long,
    val title: String,
    val href: String? = null,
    @SerialName("start_s") val startS: Double? = null,
)

@Serializable
data class FileDto(
    val id: Long,
    val path: String,
    val size: Long,
    val missing: Boolean,
    @SerialName("content_type") val contentType: String,
    @SerialName("content_url") val contentUrl: String,
    @SerialName("duration_s") val durationS: Double? = null,
    @SerialName("track_no") val trackNo: Long? = null,
)

@Serializable
data class ListeningRequestDto(
    val seconds: Long,
    @SerialName("client_id") val clientId: String? = null,
    @SerialName("started_at") val startedAt: Long? = null,
)

@Serializable
data class ListeningInfoDto(
    val id: Long,
    @SerialName("item_id") val itemId: Long,
    val seconds: Long,
    @SerialName("started_at") val startedAt: Long,
)

@Serializable
data class ReadingRequestDto(
    val seconds: Long,
    @SerialName("client_id") val clientId: String? = null,
    @SerialName("started_at") val startedAt: Long? = null,
    val words: Long? = null,
)

@Serializable
data class ReadingInfoDto(
    val id: Long,
    @SerialName("item_id") val itemId: Long,
    val seconds: Long,
    @SerialName("started_at") val startedAt: Long,
    val words: Long? = null,
)

@Serializable
data class PageInfoDto(
    val index: Int,
    val name: String,
    val width: Int? = null,
    val height: Int? = null,
    /** The readers skip it (ADR 0039 slice 13); absent from older servers and older manifests. */
    val hidden: Boolean = false,
)

@Serializable
data class PagesResponseDto(
    val count: Int,
    val pages: List<PageInfoDto>,
    /** Null: a server that cannot hide pages. */
    @SerialName("hidden_revision") val hiddenRevision: Long? = null,
)

/** What hiding or showing a page concerns. */
@Serializable
data class PageChangeDto(
    val comics: Int,
    val exact: Boolean,
    @SerialName("page_only") val pageOnly: Boolean,
)

@Serializable
data class PageRefDto(
    @SerialName("item_id") val itemId: Long,
    val index: Int,
)

@Serializable
data class RepeatedPageDto(
    @SerialName("item_id") val itemId: Long,
    @SerialName("work_id") val workId: Long,
    val index: Int,
    val label: String,
)

/** A picture that is in several comics of a series, or was hidden in it. */
@Serializable
data class RepeatedGroupDto(
    val hidden: Boolean,
    val count: Int,
    val pages: List<RepeatedPageDto>,
    val sample: PageRefDto,
    val crc: Long? = null,
    val size: Long? = null,
)

@Serializable
data class RepeatedPagesDto(
    val groups: List<RepeatedGroupDto>,
)

@Serializable
data class ProgressInfoDto(
    @SerialName("item_id") val itemId: Long,
    /** A Readium Locator for books (`BookPosition` in `:feature:reader` reads it); other shapes for audio and comics. */
    val locator: JsonObject,
    val percent: Double,
    @SerialName("updated_at") val updatedAt: Long,
    @SerialName("changed_at") val changedAt: Long,
    @SerialName("device_id") val deviceId: Long? = null,
    @SerialName("position_s") val positionS: Double? = null,
)

@Serializable
data class PutProgressRequestDto(
    val locator: JsonObject,
    val percent: Double,
    @SerialName("updated_at") val updatedAt: Long,
    @SerialName("position_s") val positionS: Double? = null,
)

/** The `409 stale_progress` body: the position the server keeps is newer than the one sent. */
@Serializable
data class ProgressConflictDto(
    val error: String,
    val message: String,
    val current: ProgressInfoDto,
)

@Serializable
data class SeriesSummaryDto(
    val id: Long,
    val name: String,
    @SerialName("work_count") val workCount: Long,
    @SerialName("finished_count") val finishedCount: Long,
    @SerialName("cover_url") val coverUrl: String? = null,
    @SerialName("cover_work_id") val coverWorkId: Long? = null,
    /** How many of its books match the search and filter; absent from older servers. */
    @SerialName("matching_count") val matchingCount: Long? = null,
    /** The formats of its books; absent from servers that do not say. */
    val kinds: List<ItemKind> = emptyList(),
)

/** `GET /library` (ADR 0034): books and series in one list. */
@Serializable
data class LibraryPageDto(
    /** Cards in all. */
    val total: Long,
    /** Books that match in all, those inside series cards included. */
    @SerialName("work_total") val workTotal: Long,
    val limit: Long,
    val offset: Long,
    val items: List<LibraryEntryDto>,
)

/** One card: exactly one of the two is there. */
@Serializable
data class LibraryEntryDto(
    val work: WorkSummaryDto? = null,
    val series: SeriesSummaryDto? = null,
)

@Serializable
data class SeriesPageDto(
    val total: Long,
    val limit: Long,
    val offset: Long,
    val items: List<SeriesSummaryDto>,
)

@Serializable
data class SeriesWorkDto(
    val id: Long,
    val title: String,
    val kinds: List<ItemKind>,
    val missing: Boolean,
    @SerialName("chapter_number") val chapterNumber: Double? = null,
    @SerialName("cover_url") val coverUrl: String? = null,
    @SerialName("item_id") val itemId: Long? = null,
    @SerialName("my_read_status") val myReadStatus: ReadStatus? = null,
    @SerialName("progress_percent") val progressPercent: Double? = null,
    @SerialName("series_index") val seriesIndex: Double? = null,
    val subtitle: String? = null,
    @SerialName("volume_number") val volumeNumber: Double? = null,
    @SerialName("volume_end") val volumeEnd: Double? = null,
    @SerialName("chapter_end") val chapterEnd: Double? = null,
)

/** What there is of a series and what is missing (ADR 0039). */
@Serializable
data class CompletenessDto(
    val missing: List<String> = emptyList(),
    /** `ongoing`, `finished`, `hiatus` or `cancelled`. */
    val status: String? = null,
    @SerialName("total_volumes") val totalVolumes: Long? = null,
    @SerialName("total_chapters") val totalChapters: Long? = null,
    /** `volume`, `chapter` or `book`. */
    val unit: String? = null,
    val have: Long? = null,
)

@Serializable
data class SeriesDetailDto(
    val id: Long,
    val name: String,
    @SerialName("work_count") val workCount: Long,
    @SerialName("finished_count") val finishedCount: Long,
    val authors: List<ContributorDto>,
    val genres: List<String>,
    val tags: List<String>,
    val works: List<SeriesWorkDto>,
    @SerialName("age_rating") val ageRating: String? = null,
    @SerialName("cover_url") val coverUrl: String? = null,
    @SerialName("cover_work_id") val coverWorkId: Long? = null,
    @SerialName("reading_direction") val readingDirection: ReadingDirection? = null,
    val description: String? = null,
    @SerialName("published_year") val publishedYear: Long? = null,
    val source: SourceInfoDto? = null,
    val completeness: CompletenessDto? = null,
)

/** Where a work's or a series' description comes from (ADR 0029). */
@Serializable
data class SourceInfoDto(
    /** `anilist`. */
    val provider: String,
    /** The name to show: `AniList`. */
    val name: String,
    val url: String,
)

@Serializable
data class DeviceInfoDto(
    val id: Long,
    val name: String,
    @SerialName("created_at") val createdAt: Long,
    @SerialName("last_seen") val lastSeen: Long,
    val current: Boolean,
)

/** An ebook and its audiobook in step (ADR 0040). */
@Serializable
data class InStepDto(
    val level: Int,
    @SerialName("ebook_item_id") val ebookItemId: Long,
    @SerialName("audio_item_id") val audioItemId: Long,
    /** `[seconds, index into chapters, progression]`. */
    val anchors: List<List<Double>>,
    val chapters: List<String>,
    val titles: List<InStepTitleDto>,
    @SerialName("made_at") val madeAt: Long,
)

@Serializable
data class InStepTitleDto(
    val seconds: Double,
    val title: String,
)
