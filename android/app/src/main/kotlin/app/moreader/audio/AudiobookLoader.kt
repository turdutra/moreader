package app.moreader.audio

import app.moreader.data.api.FileDto
import app.moreader.data.api.MoreaderApi
import app.moreader.data.model.ContributorRole
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope

/** A file of the book and where Media3 reads it from. */
data class BookTrack(
    val spec: TrackSpec,
    val url: String,
    val mimeType: String?,
)

/** Everything the player needs to start an audiobook. */
data class Audiobook(
    val itemId: Long,
    val workId: Long,
    val title: String,
    val authors: String,
    /** Absolute URL of the full-size cover, or null. */
    val coverUrl: String?,
    val tracks: List<BookTrack>,
    val timeline: Timeline,
    val chapters: List<Chapter>,
    val saved: SavedPosition?,
    val savedUpdatedAt: Long?,
)

/** Loads an audiobook from the API: item, files, chapters and the saved position. */
class AudiobookLoader(
    private val api: MoreaderApi,
) {
    suspend fun load(itemId: Long): Audiobook =
        coroutineScope {
            val item = async { api.item(itemId) }
            val files = async { api.itemFiles(itemId) }
            // Chapters and the saved position are nice to have: the book still plays without them.
            val chapters =
                async { runCatching { api.chapters(itemId) }.onFailure { if (it is CancellationException) throw it }.getOrNull() }
            val progress =
                async { runCatching { api.progress(itemId) }.onFailure { if (it is CancellationException) throw it }.getOrNull() }

            val detail = item.await()
            val playable = sortTracks(files.await().filter { !it.missing })
            if (playable.isEmpty()) throw NoAudioFilesException()

            var specs =
                playable.map {
                    TrackSpec(it.id, it.durationS?.takeIf { d -> d > 0 } ?: estimateSeconds(it.size), basename(it.path))
                }
            // One file without a length: trust the item's total.
            if (playable.size == 1 && playable[0].durationS?.let { it > 0 } != true && (detail.durationS ?: 0.0) > 0) {
                specs = listOf(specs[0].copy(durationS = detail.durationS!!))
            }
            val timeline = Timeline(specs)
            val rows = chapters.await().orEmpty().map { it.title to it.startS }
            val real = Chapters.fromRows(rows, timeline.totalS)
            val progressRow = progress.await()
            Audiobook(
                itemId = itemId,
                workId = detail.workId,
                title = detail.workTitle,
                authors = detail.authors.filter { it.role == ContributorRole.Author }.joinToString(", ") { it.name },
                coverUrl = detail.coverUrl?.let { api.resolve(it, mapOf("size" to "full")).toString() },
                tracks = playable.mapIndexed {
                    i,
                    f,
                    ->
                    BookTrack(specs[i], api.fileUrl(f.id).toString(), f.contentType.takeIf { it.startsWith("audio/") })
                },
                timeline = timeline,
                chapters = real.ifEmpty { Chapters.fromTracks(timeline) },
                saved = progressRow?.let { SavedPosition(it.positionS, it.percent) },
                savedUpdatedAt = progressRow?.updatedAt,
            )
        }

    companion object {
        /** A guess for a file the scanner could not measure: about 96 kbit/s. Only seeking is affected. */
        fun estimateSeconds(sizeBytes: Long): Double = sizeBytes.coerceAtLeast(0) / 12_000.0

        fun basename(path: String): String = path.substringAfterLast('/').substringBeforeLast('.')

        /** Track number first, then the file name with numbers compared as numbers (`2` before `10`). */
        fun sortTracks(files: List<FileDto>): List<FileDto> =
            files.sortedWith(
                compareBy<FileDto> { it.trackNo ?: Long.MAX_VALUE }.thenComparator { a, b -> naturalCompare(a.path, b.path) },
            )

        fun naturalCompare(
            a: String,
            b: String,
        ): Int {
            var i = 0
            var j = 0
            while (i < a.length && j < b.length) {
                if (a[i].isDigit() && b[j].isDigit()) {
                    var ie = i
                    while (ie < a.length && a[ie].isDigit()) ie++
                    var je = j
                    while (je < b.length && b[je].isDigit()) je++
                    val na = a.substring(i, ie).trimStart('0')
                    val nb = b.substring(j, je).trimStart('0')
                    if (na.length != nb.length) return na.length - nb.length
                    val c = na.compareTo(nb)
                    if (c != 0) return c
                    i = ie
                    j = je
                } else {
                    val c = a[i].lowercaseChar().compareTo(b[j].lowercaseChar())
                    if (c != 0) return c
                    i++
                    j++
                }
            }
            return (a.length - i) - (b.length - j)
        }
    }
}

/** Every file of the item is gone from the disk (or the item has none). */
class NoAudioFilesException : Exception("No audio file is on disk right now.")
