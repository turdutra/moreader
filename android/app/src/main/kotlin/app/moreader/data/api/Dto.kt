package app.moreader.data.api

import app.moreader.data.model.ContributorRole
import app.moreader.data.model.ItemKind
import app.moreader.data.model.ReadStatus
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
)

@Serializable
data class ErrorBodyDto(
    val error: String,
    val message: String,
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
data class FileInfoDto(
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
data class DeviceInfoDto(
    val id: Long,
    val name: String,
    @SerialName("created_at") val createdAt: Long,
    @SerialName("last_seen") val lastSeen: Long,
    val current: Boolean,
)
