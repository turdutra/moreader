package app.moreader.data.api

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

/*
 * Wire types of the import of a reading history (ADR 0039). Checked against openapi.json by ApiContractTest.
 */

@Serializable
enum class ImportSourceDto {
    @SerialName("goodreads")
    Goodreads,

    @SerialName("storygraph")
    StoryGraph,
}

@Serializable
enum class ImportStateDto {
    @SerialName("library")
    Library,

    @SerialName("new")
    New,

    @SerialName("already_there")
    AlreadyThere,

    @SerialName("nothing")
    Nothing,

    @SerialName("age_limit")
    AgeLimit,

    @SerialName("unreadable")
    Unreadable,
}

@Serializable
enum class ImportProblemDto {
    @SerialName("no_title")
    NoTitle,

    @SerialName("not_text")
    NotText,

    @SerialName("broken")
    Broken,
}

@Serializable
data class ImportLineDto(
    val line: Long,
    val title: String,
    val state: ImportStateDto,
    val author: String? = null,
    @SerialName("work_id") val workId: Long? = null,
    @SerialName("work_title") val workTitle: String? = null,
    val problem: ImportProblemDto? = null,
)

@Serializable
data class ImportCountsDto(
    val lines: Long,
    val library: Long,
    val new: Long,
    @SerialName("already_there") val alreadyThere: Long,
    val unreadable: Long,
    val nothing: Long,
    @SerialName("age_limit") val ageLimit: Long,
    val books: Long,
    val reads: Long,
    val reviews: Long,
    val shelved: Long,
    @SerialName("shelves_left_out") val shelvesLeftOut: Long,
)

@Serializable
data class ImportPreviewDto(
    val source: ImportSourceDto,
    val counts: ImportCountsDto,
    val shelves: List<String>,
    val lines: List<ImportLineDto>,
)

@Serializable
data class ImportResultDto(
    val source: ImportSourceDto,
    val counts: ImportCountsDto,
    /** Null when there was nothing to add. */
    val id: Long? = null,
)

@Serializable
data class ImportInfoDto(
    val id: Long,
    val source: ImportSourceDto,
    @SerialName("created_at") val createdAt: Long,
    val books: Long,
    val reads: Long,
    val reviews: Long,
    val shelved: Long,
    @SerialName("undone_at") val undoneAt: Long? = null,
    /** Null once it cannot be taken back. */
    @SerialName("undo_until") val undoUntil: Long? = null,
)

@Serializable
data class ImportUndoneDto(
    val reads: Long,
    val reviews: Long,
    val shelved: Long,
)
