package app.moreader.data.api

import app.moreader.data.model.ClippingKind
import app.moreader.data.model.ItemKind
import app.moreader.data.model.ReadFormat
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonObject

/*
 * Wire types of the Journal and Clippings (ADR 0023, "API"). Checked against openapi.json by ApiContractTest.
 */

/** A rectangle of a page as fractions of it, from the top left. */
@Serializable
data class ClippingRectDto(
    val x: Double,
    val y: Double,
    val w: Double,
    val h: Double,
)

@Serializable
data class ClippingInfoDto(
    val id: String,
    @SerialName("work_id") val workId: Long,
    val kind: ClippingKind,
    @SerialName("created_at") val createdAt: Long,
    @SerialName("updated_at") val updatedAt: Long,
    @SerialName("item_id") val itemId: Long? = null,
    @SerialName("item_kind") val itemKind: ItemKind? = null,
    val locator: JsonObject? = null,
    val note: String? = null,
    @SerialName("page_index") val pageIndex: Long? = null,
    @SerialName("position_s") val positionS: Double? = null,
    val quote: String? = null,
    val rect: ClippingRectDto? = null,
    @SerialName("source_highlight_id") val sourceHighlightId: String? = null,
    @SerialName("span_s") val spanS: Double? = null,
)

/** A row of the changes feed. */
@Serializable
data class ClippingChangeDto(
    val id: String,
    @SerialName("work_id") val workId: Long,
    val kind: ClippingKind,
    @SerialName("created_at") val createdAt: Long,
    @SerialName("updated_at") val updatedAt: Long,
    val deleted: Boolean,
    @SerialName("item_id") val itemId: Long? = null,
    @SerialName("item_kind") val itemKind: ItemKind? = null,
    val locator: JsonObject? = null,
    val note: String? = null,
    @SerialName("page_index") val pageIndex: Long? = null,
    @SerialName("position_s") val positionS: Double? = null,
    val quote: String? = null,
    val rect: ClippingRectDto? = null,
    @SerialName("source_highlight_id") val sourceHighlightId: String? = null,
    @SerialName("span_s") val spanS: Double? = null,
)

/** The book of a Journal entry or a clipping. */
@Serializable
data class ReadWorkDto(
    val id: Long,
    val title: String,
    val authors: List<ContributorDto>,
    @SerialName("cover_url") val coverUrl: String? = null,
    /** The book's files are gone: it has no page; what was written about it stays in the Journal. */
    val gone: Boolean = false,
    val series: SeriesRefDto? = null,
    /** The book's formats; null from a server that does not tell them, nor the series. */
    val kinds: List<ItemKind>? = null,
)

@Serializable
data class ClippingEntryDto(
    val id: String,
    @SerialName("work_id") val workId: Long,
    val kind: ClippingKind,
    @SerialName("created_at") val createdAt: Long,
    @SerialName("updated_at") val updatedAt: Long,
    val work: ReadWorkDto,
)

@Serializable
data class ClippingPageDto(
    val total: Long,
    val limit: Long,
    val offset: Long,
    val items: List<ClippingEntryDto>,
)

@Serializable
data class CreateClippingRequestDto(
    val kind: ClippingKind,
    val id: String? = null,
    val note: String? = null,
    val locator: JsonObject? = null,
    @SerialName("page_index") val pageIndex: Long? = null,
    val rect: ClippingRectDto? = null,
    @SerialName("position_s") val positionS: Double? = null,
    @SerialName("span_s") val spanS: Double? = null,
    @SerialName("source_highlight_id") val sourceHighlightId: String? = null,
)

@Serializable
data class JournalProgressDto(
    @SerialName("item_id") val itemId: Long,
    @SerialName("item_kind") val itemKind: ItemKind,
    val percent: Double,
    @SerialName("updated_at") val updatedAt: Long,
)

@Serializable
data class JournalEntryDto(
    val work: ReadWorkDto,
    /** Only in `reading_now`. */
    val progress: JournalProgressDto? = null,
)

@Serializable
data class UnreadReviewDto(
    val work: ReadWorkDto,
)

/** `GET /me/journal`: the app builds its timeline from Room and takes only the books from here. */
@Serializable
data class JournalPageDto(
    val total: Long,
    val limit: Long,
    val offset: Long,
    val items: List<JournalEntryDto>,
    @SerialName("reading_now") val readingNow: List<JournalEntryDto>,
    @SerialName("reviews_without_read") val reviewsWithoutRead: List<UnreadReviewDto>,
)

/** The stats strip of one year. */
@Serializable
data class JournalSummaryDto(
    val year: Long,
    @SerialName("books_finished") val booksFinished: Long,
    @SerialName("distinct_works") val distinctWorks: Long,
    @SerialName("pages_read") val pagesRead: Long,
    @SerialName("hours_listened") val hoursListened: Double,
    @SerialName("rating_count") val ratingCount: Long,
    @SerialName("average_rating") val averageRating: Double? = null,
    val goal: Long? = null,
    /** Null from an older server. */
    @SerialName("hours_read") val hoursRead: Double? = null,
)

@Serializable
data class MonthCountDto(
    val month: Long,
    val ebook: Long,
    val audiobook: Long,
    val unknown: Long,
)

@Serializable
data class ScopeInfoDto(
    @SerialName("books_finished") val booksFinished: Long,
    @SerialName("distinct_works") val distinctWorks: Long,
    @SerialName("pages_read") val pagesRead: Long,
    @SerialName("hours_listened") val hoursListened: Double,
    @SerialName("rating_count") val ratingCount: Long,
    @SerialName("average_rating") val averageRating: Double? = null,
    /** Books finished per genre, most first; empty from an older server. */
    val genres: List<GenreBooksDto> = emptyList(),
    @SerialName("hours_read") val hoursRead: Double? = null,
    @SerialName("best_rated") val bestRated: List<RatedBookDto> = emptyList(),
    @SerialName("top_authors") val topAuthors: List<TopAuthorDto> = emptyList(),
)

@Serializable
data class RatedBookDto(
    @SerialName("work_id") val workId: Long,
    val title: String,
    @SerialName("rating_half_stars") val ratingHalfStars: Long,
)

@Serializable
data class TopAuthorDto(
    val id: Long,
    val name: String,
    val books: Long,
)

@Serializable
data class ActivityDayDto(
    val date: String,
    @SerialName("read_s") val readS: Long,
    @SerialName("listened_s") val listenedS: Long,
)

/** `GET /me/activity`: the calendar and the streaks. */
@Serializable
data class ActivityInfoDto(
    val year: Long,
    val days: List<ActivityDayDto>,
    @SerialName("current_streak") val currentStreak: Long,
    @SerialName("longest_streak") val longestStreak: Long,
)

@Serializable
data class GenreBooksDto(
    val slug: String,
    val books: Long,
)

/** `GET /me/stats`: the charts behind the strip. */
@Serializable
data class StatsInfoDto(
    val year: Long,
    val months: List<MonthCountDto>,
    val selected: ScopeInfoDto,
    @SerialName("all_time") val allTime: ScopeInfoDto,
)

/** "I read this before": a read (of a month, or of unknown date) and its review together. */
@Serializable
data class PastReadRequestDto(
    val body: String = "",
    @SerialName("rating_half_stars") val ratingHalfStars: Long? = null,
    val year: Long? = null,
    val month: Long? = null,
    @SerialName("format_hint") val formatHint: ReadFormat? = null,
)

@Serializable
data class PastReadResponseDto(
    val read: ReadInfoDto,
    val review: ReviewInfoDto,
)

@Serializable
data class ReadingGoalDto(
    val year: Long,
    val books: Long? = null,
)

@Serializable
data class ReadingGoalRequestDto(
    val books: Long? = null,
)
