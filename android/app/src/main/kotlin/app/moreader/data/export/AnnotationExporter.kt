package app.moreader.data.export

import app.moreader.data.api.MoreaderApi
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.File

/**
 * The Markdown export of a book's highlights and bookmarks (ADR 0020), made by the server. What was marked offline is
 * sent first, so it is in the file. The file lands in `cacheDir/exports`, the one folder the share sheet may read.
 */
class AnnotationExporter(
    private val api: MoreaderApi,
    private val cacheDir: File,
    /** Sends the outbox; what still waits afterwards is missing from the export. */
    private val flush: suspend () -> Unit,
) {
    suspend fun export(itemId: Long): File {
        flush()
        val item = api.item(itemId)
        return withContext(Dispatchers.IO) {
            // Only the latest export is kept.
            clear(cacheDir)
            val file = File(dir(cacheDir), fileName(item.workTitle))
            api.exportAnnotations(item.workId, file)
            file
        }
    }

    companion object {
        fun dir(cacheDir: File): File = File(cacheDir, "exports")

        fun clear(cacheDir: File) {
            dir(cacheDir).deleteRecursively()
        }

        /** A file name from a book title: no path characters, not too long. */
        fun fileName(title: String): String {
            val safe =
                title
                    .map { if (it.isLetterOrDigit() || it in " -_()'") it else ' ' }
                    .joinToString("")
                    .replace(Regex(" +"), " ")
                    .trim()
                    .take(80)
                    .trim()
            return "${safe.ifEmpty { "book" }} - notes.md"
        }
    }
}
