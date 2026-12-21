package app.moreader.data.api

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// Wire types of "Identify" (ADR 0022), checked against openapi.json like those of Dto.kt.

/** A possible identity for a book, from one provider. */
@Serializable
data class CandidateDto(
    val provider: String,
    @SerialName("external_id") val externalId: String,
    val title: String,
    val authors: List<String> = emptyList(),
    val subtitle: String? = null,
    @SerialName("published_year") val publishedYear: Long? = null,
    /** A path on this server (`/api/v1/candidates/cover?...`), or null. */
    @SerialName("cover_url") val coverUrl: String? = null,
)

/** The answer of a search by hand. */
@Serializable
data class CandidateListDto(
    val candidates: List<CandidateDto>,
    /** One line for each provider that failed. */
    val errors: List<String>,
)

/** Where a work stands in matching; only what the app shows. */
@Serializable
data class WorkMatchDto(
    /** The candidates stored by the last automatic match, best first. */
    val candidates: List<CandidateDto>,
)

@Serializable
data class ApplyRequestDto(
    val provider: String,
    @SerialName("external_id") val externalId: String,
)
