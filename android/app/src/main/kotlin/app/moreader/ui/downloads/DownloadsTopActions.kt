package app.moreader.ui.downloads

import androidx.compose.foundation.layout.Box
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import app.moreader.R
import app.moreader.data.phone.PhoneImporter
import app.moreader.ui.common.formatBytes
import app.moreader.ui.phone.PhoneTags
import app.moreader.ui.phone.rememberBookPicker

/**
 * The top bar of the Downloads tab: the gear (download settings) and one menu of actions: add books from the phone,
 * check for changes, remove the finished books, remove all downloads.
 *
 * @param importer null in tests that add no books
 */
@Composable
fun DownloadsTopActions(
    state: DownloadsState,
    importer: PhoneImporter?,
    onSettings: () -> Unit,
    onCheck: () -> Unit,
    onRemoveFinished: () -> Unit,
    onRemoveAll: () -> Unit,
) {
    var open by remember { mutableStateOf(false) }
    var confirmAll by remember { mutableStateOf(false) }
    var confirmFinished by remember { mutableStateOf(false) }
    // Remembered outside the menu: the menu is gone while the system's file picker is open.
    val pick = importer?.let { rememberBookPicker(it) }
    IconButton(onClick = onSettings, modifier = Modifier.testTag(DownloadsTags.GEAR)) {
        Icon(Icons.Filled.Settings, contentDescription = stringResource(R.string.downloads_settings))
    }
    Box {
        IconButton(onClick = { open = true }, modifier = Modifier.testTag(DownloadsTags.MORE)) {
            Icon(Icons.Filled.MoreVert, contentDescription = stringResource(R.string.downloads_more))
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            @Composable
            fun item(
                text: Int,
                enabled: Boolean,
                tag: String,
                action: () -> Unit,
            ) = DropdownMenuItem(
                text = { Text(stringResource(text)) },
                enabled = enabled,
                modifier = Modifier.testTag(tag),
                onClick = {
                    open = false
                    action()
                },
            )
            if (pick != null) item(R.string.phone_add, true, PhoneTags.ADD, pick)
            item(R.string.downloads_check, !state.checking, DownloadsTags.CHECK, onCheck)
            item(R.string.downloads_remove_finished, state.finished.isNotEmpty(), DownloadsTags.REMOVE_FINISHED) {
                confirmFinished = true
            }
            item(R.string.downloads_delete_all, state.items.size > state.phoneBooks.size, DownloadsTags.DELETE_ALL) {
                confirmAll = true
            }
        }
    }
    if (confirmAll) {
        ConfirmRemoval(
            title = stringResource(R.string.downloads_delete_all_title),
            body = stringResource(R.string.downloads_delete_all_body, formatBytes(state.downloadedBytes)),
            action = stringResource(R.string.downloads_delete_all),
            tag = DownloadsTags.DELETE_ALL_CONFIRM,
            onConfirm = onRemoveAll,
            onDismiss = { confirmAll = false },
        )
    }
    if (confirmFinished) {
        val count = state.finished.size
        val body =
            pluralStringResource(
                R.plurals.downloads_remove_finished_body,
                count,
                count,
                formatBytes(state.finished.sumOf { it.bytes }),
            )
        val phoneToo = state.finished.any { it.itemId in state.phoneBooks }
        ConfirmRemoval(
            title = stringResource(R.string.downloads_remove_finished_title),
            body = if (phoneToo) body + "\n\n" + stringResource(R.string.phone_remove_finished_note) else body,
            action = stringResource(R.string.finished_remove),
            tag = DownloadsTags.REMOVE_FINISHED_CONFIRM,
            onConfirm = onRemoveFinished,
            onDismiss = { confirmFinished = false },
        )
    }
}

@Composable
internal fun ConfirmRemoval(
    title: String,
    body: String,
    action: String,
    tag: String,
    onConfirm: () -> Unit,
    onDismiss: () -> Unit,
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(title) },
        text = { Text(body) },
        confirmButton = {
            TextButton(
                onClick = {
                    onDismiss()
                    onConfirm()
                },
                modifier = Modifier.testTag(tag),
            ) { Text(action) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.cancel)) } },
    )
}
