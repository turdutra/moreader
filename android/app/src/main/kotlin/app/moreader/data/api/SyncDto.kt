package app.moreader.data.api

import app.moreader.data.library.FilterStatus
import app.moreader.data.library.LibraryFilter
import app.moreader.data.model.ItemKind
import app.moreader.data.model.ReadFormat
import app.moreader.data.model.ReadStatus
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonObject

/*
 * Wire types of phase 7: the changes feed, the user's own reviews, reads, folders, hidden works and bookmarks.
 * Checked against openapi.json by ApiContractTest like the rest of this package.
 */

@Serializable
data class ReviewInfoDto(
    @SerialName("work_id") val workId: Long,
    val body: String,
    @SerialName("created_at") val createdAt: Long,
    @SerialName("updated_at") val updatedAt: Long,
    @SerialName("rating_half_stars") val ratingHalfStars: Long? = null,
)

@Serializable
data class ReviewChangeDto(
    @SerialName("work_id") val workId: Long,
    val body: String,
    @SerialName("created_at") val createdAt: Long,
    @SerialName("updated_at") val updatedAt: Long,
    val deleted: Boolean,
    @SerialName("rating_half_stars") val ratingHalfStars: Long? = null,
)

@Serializable
data class ReadInfoDto(
    val id: Long,
    @SerialName("work_id") val workId: Long,
    val status: ReadStatus,
    @SerialName("created_at") val createdAt: Long,
    @SerialName("updated_at") val updatedAt: Long,
    @SerialName("started_on") val startedOn: String? = null,
    @SerialName("finished_on") val finishedOn: String? = null,
    @SerialName("format_hint") val formatHint: ReadFormat? = null,
    /** `day` (also when absent), `month` (`finished_on` is the 1st) or `unknown` (finished, no dates). */
    @SerialName("date_precision") val datePrecision: String? = null,
)

@Serializable
data class ReadChangeDto(
    val id: Long,
    @SerialName("work_id") val workId: Long,
    val status: ReadStatus,
    @SerialName("created_at") val createdAt: Long,
    @SerialName("updated_at") val updatedAt: Long,
    val deleted: Boolean,
    @SerialName("started_on") val startedOn: String? = null,
    @SerialName("finished_on") val finishedOn: String? = null,
    @SerialName("format_hint") val formatHint: ReadFormat? = null,
    /** `day` (also when absent), `month` (`finished_on` is the 1st) or `unknown` (finished, no dates). */
    @SerialName("date_precision") val datePrecision: String? = null,
)

@Serializable
data class CollectionChangeDto(
    val id: Long,
    val name: String,
    val kind: String,
    val ordered: Boolean,
    val visibility: String,
    val position: Long,
    @SerialName("created_at") val createdAt: Long,
    @SerialName("updated_at") val updatedAt: Long,
    val deleted: Boolean,
    @SerialName("cover_work_id") val coverWorkId: Long? = null,
    val description: String? = null,
    val filter: JsonObject? = null,
    @SerialName("parent_id") val parentId: Long? = null,
)

@Serializable
data class CollectionWorkChangeDto(
    @SerialName("collection_id") val collectionId: Long,
    @SerialName("work_id") val workId: Long,
    val position: Long,
    @SerialName("added_at") val addedAt: Long,
    @SerialName("updated_at") val updatedAt: Long,
    val deleted: Boolean,
)

@Serializable
data class HiddenChangeDto(
    @SerialName("work_id") val workId: Long,
    @SerialName("created_at") val createdAt: Long,
    @SerialName("updated_at") val updatedAt: Long,
    val deleted: Boolean,
)

@Serializable
data class BookmarkInfoDto(
    val id: String,
    @SerialName("item_id") val itemId: Long,
    val kind: String,
    val locator: JsonObject,
    @SerialName("created_at") val createdAt: Long,
    @SerialName("updated_at") val updatedAt: Long,
    val color: String? = null,
    val note: String? = null,
    val page: Long? = null,
)

@Serializable
data class AnnotationChangeDto(
    val id: String,
    @SerialName("item_id") val itemId: Long,
    val kind: String,
    val locator: JsonObject,
    @SerialName("created_at") val createdAt: Long,
    @SerialName("updated_at") val updatedAt: Long,
    val deleted: Boolean,
    val color: String? = null,
    val note: String? = null,
    val page: Long? = null,
)

/**
 * What a server restored from an older copy still has for sure (ADR 0038): all that was stored up to [knownUntil] (unix
 * seconds). Items and works up to [knownItem] and [knownWork] are the books they were; a higher id may be another's now.
 */
@Serializable
data class RestoredInfoDto(
    @SerialName("known_until") val knownUntil: Long,
    @SerialName("known_item") val knownItem: Long,
    @SerialName("known_work") val knownWork: Long,
)

/**
 * `GET /me/changes`. [resync] is true when an admin changed what this user may see since the cursor the client
 * sent: the client drops what it cached from the server and fetches everything again (ADR 0015). A server that
 * does not send the field means false.
 */
@Serializable
data class ChangesInfoDto(
    @SerialName("server_time") val serverTime: Long,
    val reviews: List<ReviewChangeDto>,
    val reads: List<ReadChangeDto>,
    val collections: List<CollectionChangeDto>,
    @SerialName("collection_works") val collectionWorks: List<CollectionWorkChangeDto>,
    @SerialName("hidden_works") val hiddenWorks: List<HiddenChangeDto>,
    val annotations: List<AnnotationChangeDto>,
    /** Absent from a server older than the Journal. */
    val clippings: List<ClippingChangeDto> = emptyList(),
    val resync: Boolean = false,
    /** Set when the server was restored from an older copy since the cursor (ADR 0038); the answer is then complete. */
    val restored: RestoredInfoDto? = null,
    /** The libraries the user unticked, the whole list every time; null from a server that does not send it. */
    @SerialName("hidden_libraries") val hiddenLibraries: List<Long>? = null,
    /** The account's settings (ADR 0025), the current ones every time; null from a server that does not send them. */
    val settings: AccountSettingsDto? = null,
    /** Counts up when a comic page is hidden or shown (ADR 0039 slice 13); null: an older server. */
    @SerialName("hidden_pages_revision") val hiddenPagesRevision: Long? = null,
)

/**
 * The account's settings (ADR 0025): `GET /me/settings`. A null language, appearance or translation language was
 * never chosen: the device keeps its own.
 */
@Serializable
data class AccountSettingsDto(
    val dictionaries: List<String>,
    @SerialName("setup_done") val setupDone: Boolean,
    @SerialName("ui_language") val uiLanguage: String? = null,
    val appearance: String? = null,
    @SerialName("translation_target") val translationTarget: String? = null,
    /** The Library's default filter (ADR 0023 amendment); null: none. */
    @SerialName("library_filter") val libraryFilter: LibraryFilterDto? = null,
    /** The Library's default sort, as `sort` of `GET /works`; null: by title. */
    @SerialName("library_sort") val librarySort: String? = null,
    /** Looked-up words are kept (ADR 0039). Absent from older servers: kept. */
    @SerialName("keep_words") val keepWords: Boolean? = null,
)

/** The account's default Library filter. "On this phone" is not part of it: it stays on its device. */
@Serializable
data class LibraryFilterDto(
    val formats: List<ItemKind> = emptyList(),
    val genres: List<String> = emptyList(),
    /** `unread want reading finished abandoned`; "Not started" is the first two. */
    val statuses: List<String> = emptyList(),
    val libraries: List<Long> = emptyList(),
    val languages: List<String> = emptyList(),
    @SerialName("show_hidden") val showHidden: Boolean = false,
    @SerialName("needs_review") val needsReview: Boolean = false,
    /** Null: not said (a server without shelves; a `PATCH` without it keeps what is stored). */
    val shelves: List<Long>? = null,
    val tags: List<String>? = null,
) {
    fun toFilter() =
        LibraryFilter(
            formats = formats.filter { it != ItemKind.Unknown }.toSet(),
            genres = genres.toSet(),
            statuses = FilterStatus.entries.filter { status -> status.serverValues.any { it in statuses } }.toSet(),
            libraries = libraries.toSet(),
            languages = languages.toSet(),
            showHidden = showHidden,
            needsReview = needsReview,
            shelves = shelves.orEmpty().toSet(),
            tags = tags.orEmpty().toSet(),
        )
}

/** [shelved]: the server has shelves, so that an empty choice of them is said too. */
fun LibraryFilter.toDto(shelved: Boolean = false) =
    LibraryFilterDto(
        formats = formats.sorted(),
        genres = genres.sorted(),
        statuses = statuses.sorted().flatMap { it.serverValues },
        libraries = libraries.sorted(),
        languages = languages.sorted(),
        showHidden = showHidden,
        needsReview = needsReview,
        shelves = if (shelved) shelves.filter { it > 0 }.sorted() else null,
        tags = if (shelved) tags.sorted() else null,
    )

/** A genre in use and how many of the books one may see have it. */
@Serializable
data class GenreCountDto(
    val slug: String,
    val count: Long,
)

@Serializable
data class LanguageCountDto(
    val code: String,
    val count: Long,
)

@Serializable
data class FormatCountDto(
    val kind: ItemKind,
    val count: Long,
)

/** `GET /facets`: what there is to filter by. An older server has no such route. */
@Serializable
data class FacetsDto(
    val genres: List<GenreCountDto>,
    val formats: List<FormatCountDto>,
    val languages: List<LanguageCountDto>,
    /** The 50 tags of most books, or those that match `tag_q`; absent from older servers. */
    val tags: List<TagCountDto> = emptyList(),
    val shelves: List<ShelfCountDto> = emptyList(),
)

@Serializable
data class TagCountDto(
    val tag: String,
    val count: Long,
)

@Serializable
data class ShelfCountDto(
    val id: Long,
    val name: String,
    val count: Long,
    @SerialName("parent_id") val parentId: Long? = null,
)

/** A library the user may use. */
@Serializable
data class LibrarySummaryDto(
    val id: Long,
    val name: String,
    @SerialName("work_count") val workCount: Long,
    val hidden: Boolean,
)

@Serializable
data class MyLibrariesDto(
    @SerialName("hidden_library_ids") val hiddenLibraryIds: List<Long>,
)

@Serializable
data class ProgressSyncDto(
    @SerialName("server_time") val serverTime: Long,
    val progress: List<ProgressInfoDto>,
)

@Serializable
data class ReviewRequestDto(
    val body: String = "",
    @SerialName("rating_half_stars") val ratingHalfStars: Long? = null,
)

@Serializable
data class CreateReadRequestDto(
    val status: ReadStatus,
    @SerialName("started_on") val startedOn: String? = null,
    @SerialName("finished_on") val finishedOn: String? = null,
    @SerialName("format_hint") val formatHint: ReadFormat? = null,
)

@Serializable
data class CreateCollectionRequestDto(
    val name: String,
    val description: String? = null,
    val filter: JsonObject? = null,
    val kind: String? = null,
    val ordered: Boolean? = null,
    @SerialName("parent_id") val parentId: Long? = null,
    val visibility: String? = null,
)

@Serializable
data class CollectionInfoDto(
    val id: Long,
    val name: String,
    val kind: String,
    val ordered: Boolean,
    val visibility: String,
    val position: Long,
    val owner: String,
    val mine: Boolean,
    @SerialName("created_at") val createdAt: Long,
    @SerialName("updated_at") val updatedAt: Long,
    @SerialName("cover_work_id") val coverWorkId: Long? = null,
    val description: String? = null,
    val filter: JsonObject? = null,
    @SerialName("parent_id") val parentId: Long? = null,
)

@Serializable
data class WorkIdsDto(
    @SerialName("work_ids") val workIds: List<Long>,
)

@Serializable
data class HideRequestDto(
    @SerialName("work_ids") val workIds: List<Long>,
)

@Serializable
data class HideResponseDto(
    val hidden: Long,
    /** Those newly hidden, for Undo (ADR 0028); an older server does not say. */
    @SerialName("work_ids") val workIds: List<Long> = emptyList(),
)

// ---- selecting many (ADR 0028) ----

/** `GET /works/ids` and `/series/ids`: at most 10,000 ids, [total] says how many match. */
@Serializable
data class IdListDto(
    val total: Long,
    val ids: List<Long>,
)

@Serializable
data class SeriesWorksRequestDto(
    @SerialName("series_ids") val seriesIds: List<Long>,
    @SerialName("include_hidden") val includeHidden: Boolean = false,
)

@Serializable
data class SeriesWorkIdsDto(
    val ids: List<Long>,
)

@Serializable
data class ShowResponseDto(
    val shown: Long,
)

@Serializable
data class AddedWorksDto(
    val added: Long,
)

@Serializable
data class CreateBookmarkRequestDto(
    val color: String? = null,
    val id: String? = null,
    val locator: JsonObject? = null,
    val note: String? = null,
    val page: Long? = null,
)

/** The field names of the PATCH bodies the app sends as plain JSON objects (a `null` value means "clear it"). */
object PatchFields {
    val read = setOf("status", "started_on", "finished_on", "format_hint")
    val collection = setOf("name", "description", "ordered", "position", "cover_work_id", "visibility")
    val bookmark = setOf("color", "note")
    val annotation = setOf("color", "note")
    val clipping = setOf("note", "rect", "position_s", "span_s")
    val settings = setOf("ui_language", "appearance", "translation_target", "dictionaries", "setup_done", "keep_words")
    val work = setOf("genres", "tags", "unlock")
}

/** A word that was looked up (ADR 0039). */
@Serializable
data class WordDto(
    val id: String,
    val word: String,
    val language: String,
    val sentence: String? = null,
    val known: Boolean = false,
    val count: Long = 1,
    @SerialName("work_id") val workId: Long? = null,
    @SerialName("work_title") val workTitle: String? = null,
    @SerialName("item_id") val itemId: Long? = null,
    val locator: JsonObject? = null,
    @SerialName("created_at") val createdAt: Long = 0,
    @SerialName("updated_at") val updatedAt: Long = 0,
)

@Serializable
data class WordPageDto(
    val total: Long,
    val limit: Long,
    val offset: Long,
    val items: List<WordDto>,
)

@Serializable
data class CreateWordRequestDto(
    val id: String? = null,
    val word: String,
    val language: String,
    val sentence: String? = null,
    @SerialName("item_id") val itemId: Long? = null,
    val locator: JsonObject? = null,
)

@Serializable
data class UpdateWordRequestDto(
    val known: Boolean,
)

/** A font of the user's own (ADR 0039). */
@Serializable
data class FontDto(
    val id: Long,
    val name: String,
    val format: String,
    val size: Long,
    @SerialName("created_at") val createdAt: Long = 0,
)
