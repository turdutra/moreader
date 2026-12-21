package app.moreader.data.export

import app.moreader.data.api.MoreaderApi
import app.moreader.data.phone.PhoneIds
import app.moreader.data.sync.Mark
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.doubleOrNull
import java.io.File
import java.io.IOException

/** What was marked in a book that is only on this phone. */
data class PhoneNotes(
    val title: String,
    val author: String,
    val marks: List<Mark>,
) {
    /** Title and author, then each highlight as a quote with its note, and each bookmark as a line. */
    fun markdown(): String =
        buildString {
            appendLine("# $title")
            if (author.isNotEmpty()) appendLine().appendLine("*$author*")
            for (mark in marks) {
                appendLine()
                val text = ((mark.locator["text"] as? JsonObject)?.get("highlight") as? JsonPrimitive)?.contentOrNull
                if (text != null) {
                    text.lines().forEach { appendLine("> $it") }
                } else {
                    appendLine("- ${placeOf(mark)}")
                }
                mark.note?.let { appendLine().appendLine(it) }
            }
        }

    private fun placeOf(mark: Mark): String {
        mark.audioSeconds?.let {
            val s = it.toLong()
            return "%d:%02d:%02d".format(s / 3600, s / 60 % 60, s % 60)
        }
        val chapter = (mark.locator["title"] as? JsonPrimitive)?.contentOrNull
        val at = ((mark.locator["locations"] as? JsonObject)?.get("totalProgression") as? JsonPrimitive)?.doubleOrNull
        val page = (mark.locator["page"] as? JsonPrimitive)?.contentOrNull
        return listOfNotNull(chapter, at?.let { "${(it * 100).toInt()}%" }, page?.let { "p. $it" }).joinToString(" · ")
    }
}

/**
 * The Markdown export of a book's highlights and bookmarks (ADR 0020), made by the server. What was marked offline is
 * sent first, so it is in the file. The file lands in `cacheDir/exports`, the one folder the share sheet may read.
 */
class AnnotationExporter(
    private val api: MoreaderApi,
    private val cacheDir: File,
    /** The notes of a book that is only on this phone (ADR 0024): the server has never heard of it. */
    private val phoneNotes: suspend (itemId: Long) -> PhoneNotes? = { null },
    /** Sends the outbox; what still waits afterwards is missing from the export. */
    private val flush: suspend () -> Unit,
) {
    suspend fun export(itemId: Long): File {
        if (PhoneIds.isPhone(itemId)) return exportPhone(itemId)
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

    private suspend fun exportPhone(itemId: Long): File {
        val notes = phoneNotes(itemId) ?: throw IOException("The book is gone.")
        return withContext(Dispatchers.IO) {
            clear(cacheDir)
            val file = File(dir(cacheDir), fileName(notes.title))
            file.parentFile?.mkdirs()
            file.writeText(notes.markdown())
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
