package app.moreader.ui.player

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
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
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.ui.common.formatClock

/** A bookmark of the audiobook that is loaded. */
data class AudioBookmark(
    val id: String,
    val positionS: Double,
    val note: String?,
)

/** The bookmarks of the loaded book and what the player screen can do with them. */
data class AudioBookmarks(
    val items: List<AudioBookmark> = emptyList(),
    /** A bookmark at this time, with a note or without. */
    val onAdd: (positionS: Double, note: String?) -> Unit,
    val onOpen: (positionS: Double) -> Unit,
    val onEdit: (id: String, note: String?) -> Unit,
    val onDelete: (id: String) -> Unit,
    val onExport: () -> Unit,
)

object BookmarkTags {
    const val ADD = "player-bookmark-add"
    const val NOTE = "player-bookmark-note"
    const val SAVE = "player-bookmark-save"
    const val EXPORT = "player-bookmark-export"

    fun row(id: String) = "player-bookmark-$id"

    fun edit(id: String) = "player-bookmark-edit-$id"

    fun delete(id: String) = "player-bookmark-delete-$id"
}

@Composable
internal fun BookmarksHeading(onExport: () -> Unit) {
    Row(Modifier.fillMaxWidth().padding(top = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(stringResource(R.string.player_bookmarks), Modifier.weight(1f), style = MaterialTheme.typography.titleMedium)
        IconButton(onClick = onExport, modifier = Modifier.testTag(BookmarkTags.EXPORT)) {
            Icon(Icons.Filled.Share, contentDescription = stringResource(R.string.player_bookmarks_export))
        }
    }
}

@Composable
internal fun BookmarkRow(
    bookmark: AudioBookmark,
    onOpen: () -> Unit,
    onEdit: () -> Unit,
    onDelete: () -> Unit,
) {
    Column(Modifier.fillMaxWidth().clickable(onClick = onOpen).testTag(BookmarkTags.row(bookmark.id))) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f).padding(vertical = 8.dp)) {
                Text(formatClock(bookmark.positionS), style = MaterialTheme.typography.bodyMedium)
                bookmark.note?.let {
                    Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
            }
            IconButton(onClick = onEdit, modifier = Modifier.testTag(BookmarkTags.edit(bookmark.id))) {
                Icon(Icons.Filled.Edit, contentDescription = stringResource(R.string.player_bookmark_edit))
            }
            IconButton(onClick = onDelete, modifier = Modifier.testTag(BookmarkTags.delete(bookmark.id))) {
                Icon(Icons.Filled.Delete, contentDescription = stringResource(R.string.player_bookmark_delete))
            }
        }
        HorizontalDivider()
    }
}

/** The note of a bookmark at [positionS], new or existing. */
@Composable
internal fun BookmarkDialog(
    positionS: Double,
    note: String,
    onSave: (String) -> Unit,
    onDismiss: () -> Unit,
) {
    var text by remember { mutableStateOf(note) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.player_bookmark_at, formatClock(positionS))) },
        text = {
            OutlinedTextField(
                value = text,
                onValueChange = { text = it },
                label = { Text(stringResource(R.string.player_bookmark_note)) },
                maxLines = 5,
                modifier = Modifier.fillMaxWidth().testTag(BookmarkTags.NOTE),
            )
        },
        confirmButton = {
            TextButton(onClick = { onSave(text) }, modifier = Modifier.testTag(BookmarkTags.SAVE)) {
                Text(stringResource(R.string.player_save))
            }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.cancel)) } },
    )
}
