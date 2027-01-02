package app.moreader.data.api

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

/** The sentences of an ebook and when the audiobook speaks them (ADR 0040, level 2). */
@Serializable
data class SentencesDto(
    @SerialName("ebook_item_id") val ebookItemId: Long,
    @SerialName("audio_item_id") val audioItemId: Long,
    @SerialName("made_at") val madeAt: Long,
    val chapters: List<SentenceChapterDto>,
)

@Serializable
data class SentenceChapterDto(
    /** Index into the map's chapters. */
    val chapter: Int,
    val href: String,
    /** Characters of the file's text. */
    val length: Int,
    val sentences: List<SentenceDto>,
)

@Serializable
data class SentenceDto(
    /** Seconds on the whole audiobook. */
    val start: Double,
    val end: Double,
    val offset: Int,
    val length: Int,
    val text: String,
)

/** A speech model the server offers (admins). */
@Serializable
data class VoiceModelDto(
    val language: String,
    val name: String,
    val licence: String,
    @SerialName("licence_url") val licenceUrl: String,
    @SerialName("source_url") val sourceUrl: String,
    val size: Long,
    val installed: Boolean,
    val installing: Boolean,
    val progress: Double? = null,
    val error: String? = null,
)

/** How far a book is prepared for following the voice (admins). */
@Serializable
data class AlignmentDto(
    /** `none`, `queued`, `running`, `done`, `doubtful` or `failed`. */
    val state: String,
    val progress: Double? = null,
    val matched: Double? = null,
    val language: String? = null,
    @SerialName("model_installed") val modelInstalled: Boolean,
    val possible: Boolean,
    val reason: String? = null,
    val error: String? = null,
    @SerialName("made_at") val madeAt: Long? = null,
)
