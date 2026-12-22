package app.moreader.data.api

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// Similar books and recommendations (ADR 0027).

/** `GET /works/{id}/similar`; also how either answer is kept. */
@Serializable
data class SimilarBooksDto(
    /** `ready`, or `pending` while the server is still fetching a list. */
    val status: String,
    val items: List<SimilarBookDto>,
    val source: String? = null,
)

/** `GET /me/recommendations`. */
@Serializable
data class RecommendationsDto(
    val status: String,
    val items: List<SimilarBookDto>,
)

/** Exactly one of [work] and [external] is set. */
@Serializable
data class SimilarBookDto(
    val work: WorkSummaryDto? = null,
    val external: ExternalBookDto? = null,
    val because: List<BecauseDto> = emptyList(),
)

/** A book that is not in the library. */
@Serializable
data class ExternalBookDto(
    val id: Long,
    val title: String,
    val url: String,
    /** `hardcover` or `anilist`; [id] is unique only together with it. Answers kept from before have only Hardcover. */
    val provider: String = "hardcover",
    val authors: List<String> = emptyList(),
    /** Plain text. */
    val description: String? = null,
    @SerialName("published_year") val publishedYear: Long? = null,
    @SerialName("cover_url") val coverUrl: String? = null,
)

/** A liked book behind a recommendation. */
@Serializable
data class BecauseDto(
    @SerialName("work_id") val workId: Long,
    val title: String,
)
