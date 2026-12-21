package app.moreader.feature.reader

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.Share
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.moreader.feature.reader.marks.HighlightColor
import app.moreader.feature.reader.marks.ReaderMark
import app.moreader.feature.reader.marks.inReadingOrder
import kotlin.math.roundToInt

object MarkTags {
    const val SHEET = "reader-marks-sheet"
    const val EXPORT = "reader-marks-export"
    const val DIALOG = "reader-mark-dialog"
    const val NOTE_FIELD = "reader-mark-note"
    const val SAVE = "reader-mark-save"
    const val CLIP = "reader-mark-clip"
    const val DELETE = "reader-mark-delete"

    fun row(id: String) = "reader-mark-$id"

    fun edit(id: String) = "reader-mark-edit-$id"

    fun remove(id: String) = "reader-mark-remove-$id"

    fun color(color: HighlightColor) = "reader-mark-${color.wire}"
}

/** The highlights and bookmarks of the book in reading order: tap to jump, edit, delete, export. */
@Composable
internal fun MarksList(
    marks: List<ReaderMark>,
    onOpen: (ReaderMark) -> Unit,
    onEdit: (ReaderMark) -> Unit,
    onDelete: (ReaderMark) -> Unit,
    onExport: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Column(modifier.fillMaxWidth().testTag(MarkTags.SHEET)) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 20.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(stringResource(R.string.reader_marks), Modifier.weight(1f), style = MaterialTheme.typography.titleMedium)
            IconButton(onClick = onExport, modifier = Modifier.testTag(MarkTags.EXPORT)) {
                Icon(Icons.Filled.Share, contentDescription = stringResource(R.string.reader_marks_export))
            }
        }
        if (marks.isEmpty()) {
            Text(stringResource(R.string.reader_marks_empty), Modifier.padding(20.dp))
            return@Column
        }
        val ordered = remember(marks) { marks.inReadingOrder() }
        LazyColumn(Modifier.fillMaxWidth()) {
            items(ordered, key = { it.id }) { mark ->
                MarkRow(mark, onOpen, onEdit, onDelete)
                HorizontalDivider()
            }
        }
    }
}

@Composable
private fun MarkRow(
    mark: ReaderMark,
    onOpen: (ReaderMark) -> Unit,
    onEdit: (ReaderMark) -> Unit,
    onDelete: (ReaderMark) -> Unit,
) {
    Row(
        Modifier
            .fillMaxWidth()
            .clickable { onOpen(mark) }
            .testTag(MarkTags.row(mark.id))
            .padding(start = 20.dp, end = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        if (mark.highlight) {
            Box(Modifier.size(12.dp).background(mark.color.swatch, CircleShape))
        } else {
            Icon(ReaderIcons.Bookmark, contentDescription = null, modifier = Modifier.size(16.dp))
        }
        Column(Modifier.weight(1f).padding(vertical = 10.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            val position = mark.position
            val where =
                listOfNotNull(
                    position?.title,
                    position?.totalProgression?.let { stringResource(R.string.reader_mark_at, (it * 100).roundToInt()) },
                ).joinToString(" · ")
            Text(
                mark.quote.ifBlank { stringResource(R.string.reader_mark_bookmark) },
                maxLines = 3,
                overflow = TextOverflow.Ellipsis,
                style = MaterialTheme.typography.bodyMedium,
            )
            mark.note?.let {
                Text(
                    it,
                    maxLines = 3,
                    overflow = TextOverflow.Ellipsis,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.primary,
                )
            }
            if (where.isNotEmpty()) {
                Text(where, style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
        IconButton(onClick = { onEdit(mark) }, modifier = Modifier.testTag(MarkTags.edit(mark.id))) {
            Icon(Icons.Filled.Edit, contentDescription = stringResource(R.string.reader_mark_edit))
        }
        IconButton(onClick = { onDelete(mark) }, modifier = Modifier.testTag(MarkTags.remove(mark.id))) {
            Icon(Icons.Filled.Delete, contentDescription = stringResource(R.string.reader_mark_delete))
        }
    }
}

/** The note (and, for a highlight, the colour) of a mark; [onDelete] null for one that is not saved yet. */
@Composable
internal fun MarkDialog(
    title: String,
    color: HighlightColor?,
    note: String,
    onSave: (HighlightColor?, String) -> Unit,
    onDismiss: () -> Unit,
    onDelete: (() -> Unit)? = null,
    /** "Save as clipping" for a highlight. */
    onClip: (() -> Unit)? = null,
) {
    var chosen by remember { mutableStateOf(color) }
    var text by remember { mutableStateOf(note) }
    AlertDialog(
        modifier = Modifier.testTag(MarkTags.DIALOG),
        onDismissRequest = onDismiss,
        title = { Text(title) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                if (color != null) ColorRow(chosen, MarkTags::color, { chosen = it })
                OutlinedTextField(
                    value = text,
                    onValueChange = { text = it },
                    label = { Text(stringResource(R.string.reader_mark_note)) },
                    modifier = Modifier.fillMaxWidth().testTag(MarkTags.NOTE_FIELD),
                    maxLines = 6,
                )
                if (onClip != null) {
                    TextButton(onClick = onClip, modifier = Modifier.testTag(MarkTags.CLIP)) {
                        Text(stringResource(R.string.reader_clip))
                    }
                }
            }
        },
        confirmButton = {
            TextButton(onClick = { onSave(chosen, text) }, modifier = Modifier.testTag(MarkTags.SAVE)) {
                Text(stringResource(R.string.reader_mark_save))
            }
        },
        dismissButton = {
            Row {
                if (onDelete != null) {
                    TextButton(onClick = onDelete, modifier = Modifier.testTag(MarkTags.DELETE)) {
                        Text(stringResource(R.string.reader_mark_delete))
                    }
                }
                TextButton(onClick = onDismiss) { Text(stringResource(R.string.reader_cancel)) }
            }
        },
    )
}
