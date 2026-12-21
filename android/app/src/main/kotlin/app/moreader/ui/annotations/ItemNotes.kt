package app.moreader.ui.annotations

import app.moreader.data.sync.AnnotationRepository
import app.moreader.data.sync.Mark
import app.moreader.data.sync.MarkRefusal
import app.moreader.data.sync.MarkResult
import app.moreader.feature.reader.marks.HighlightColor
import app.moreader.feature.reader.marks.ReaderMark
import app.moreader.feature.reader.marks.ReaderNotes
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.map
import kotlinx.serialization.json.JsonObject

/** The marks of one item as the ebook reader uses them, over the app's offline [AnnotationRepository]. */
class ItemNotes(
    private val repository: AnnotationRepository,
    private val itemId: Long,
    private val onExport: () -> Unit,
    /** The words for a refusal. */
    private val message: (MarkRefusal) -> String,
) : ReaderNotes {
    override val marks: Flow<List<ReaderMark>> = repository.observe(itemId).map { list -> list.map { it.toReaderMark() } }

    override suspend fun highlight(
        locator: JsonObject,
        color: HighlightColor,
        note: String?,
    ): String? = refusal(repository.highlight(itemId, locator, color.wire, note))

    override suspend fun bookmark(locator: JsonObject): String? = refusal(repository.bookmark(itemId, locator))

    override suspend fun edit(
        id: String,
        color: HighlightColor?,
        note: String?,
    ) = repository.edit(id, color?.wire, note)

    override suspend fun remove(id: String) = repository.remove(id)

    override fun export() = onExport()

    private fun refusal(result: MarkResult): String? = (result as? MarkResult.Refused)?.let { message(it.reason) }

    private fun Mark.toReaderMark() = ReaderMark(id, isHighlight, locator, HighlightColor.of(color), note)
}
