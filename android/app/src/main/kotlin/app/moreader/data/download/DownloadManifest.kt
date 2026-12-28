package app.moreader.data.download

import app.moreader.data.api.ApiJson
import app.moreader.data.api.ChapterDto
import app.moreader.data.api.ItemDetailDto
import app.moreader.data.api.PageInfoDto
import app.moreader.data.api.WorkDetailDto
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import java.io.File

/** One file of a downloaded item, as the server described it when it was fetched. */
@Serializable
data class ManifestFile(
    @SerialName("file_id") val fileId: Long,
    /** The server's path of the file (only its extension and name are used). */
    val path: String,
    /** The name under the item's directory. */
    val name: String,
    val size: Long,
    @SerialName("content_type") val contentType: String,
    @SerialName("duration_s") val durationS: Double? = null,
    @SerialName("track_no") val trackNo: Long? = null,
    /** The server's ETag of the bytes on disk ("" while the download is unfinished). */
    val etag: String = "",
    /**
     * Set when the bytes on disk came from the phone and are not the server's (an MP3 with other tags, ADR 0024):
     * [size] is what is on disk, this what the server lists.
     */
    @SerialName("server_size") val serverSize: Long? = null,
)

/**
 * What the readers need to open a downloaded item with no server: the item and work as the API described them, the
 * files with their sizes and ETags, the chapters of an audiobook and the pages of a comic. Written next to the files
 * when a download starts; the row in Room says whether it is complete.
 */
@Serializable
data class DownloadManifest(
    @SerialName("item_id") val itemId: Long,
    @SerialName("work_id") val workId: Long,
    val kind: String,
    val item: ItemDetailDto? = null,
    val work: WorkDetailDto? = null,
    val files: List<ManifestFile> = emptyList(),
    val chapters: List<ChapterDto> = emptyList(),
    val pages: List<PageInfoDto> = emptyList(),
    /** Comics: the width the pages were fetched at (0 = the original). */
    @SerialName("page_width") val pageWidth: Int = 0,
    @SerialName("saved_at") val savedAt: Long = 0,
    /**
     * The book was deleted from the server here (ADR 0030): a "not found" for it does not remove this copy. Cleared
     * once the server shows the item again.
     */
    val kept: Boolean = false,
) {
    fun write(dir: File) {
        dir.mkdirs()
        val target = File(dir, DownloadLayout.MANIFEST)
        val part = File(dir, DownloadLayout.MANIFEST + ".part")
        part.writeText(ApiJson.encodeToString(serializer(), this))
        if (!part.renameTo(target)) {
            part.copyTo(target, overwrite = true)
            part.delete()
        }
    }

    companion object {
        fun read(dir: File): DownloadManifest? =
            try {
                File(dir, DownloadLayout.MANIFEST).takeIf { it.isFile }?.let { ApiJson.decodeFromString(serializer(), it.readText()) }
            } catch (_: Exception) {
                null
            }
    }
}
