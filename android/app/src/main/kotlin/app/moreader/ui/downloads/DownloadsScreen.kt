package app.moreader.ui.downloads

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Switch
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
import app.moreader.data.db.DownloadEntity
import app.moreader.data.download.DownloadSettings
import app.moreader.data.download.DownloadState
import app.moreader.ui.common.CoverAspect
import app.moreader.ui.common.CoverImage
import app.moreader.ui.common.MessageState
import app.moreader.ui.common.formatBytes

object DownloadsTags {
    const val LIST = "downloads-list"
    const val WIFI = "downloads-wifi"
    const val DELETE_ALL = "downloads-delete-all"
    const val DELETE_ALL_CONFIRM = "downloads-delete-all-confirm"
    const val USED = "downloads-used"

    fun row(itemId: Long) = "downloads-row-$itemId"

    fun delete(itemId: Long) = "downloads-delete-$itemId"
}

class DownloadsActions(
    val onWifiOnly: (Boolean) -> Unit,
    val onLimitGb: (Int) -> Unit,
    val onComicWidth: (Int) -> Unit,
    val onDelete: (Long) -> Unit,
    val onDeleteAll: () -> Unit,
    val onRetry: (Long) -> Unit,
    val onCheck: () -> Unit,
    val onOpen: (DownloadEntity) -> Unit,
)

/** What is on this device for offline use: sizes, delete one or all, and the settings that govern downloading. */
@Composable
fun DownloadsScreen(
    state: DownloadsState,
    coverUrl: (DownloadEntity) -> String?,
    actions: DownloadsActions,
    modifier: Modifier = Modifier,
    /** The "Background downloads" section (it reads system state, so the caller gives it). */
    background: @Composable () -> Unit = {},
) {
    var confirmAll by remember { mutableStateOf(false) }
    LazyColumn(modifier.testTag(DownloadsTags.LIST), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        item { SettingsCard(state.settings, actions) }
        item { background() }
        item {
            Row(Modifier.padding(horizontal = 16.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(
                    stringResource(R.string.downloads_used, formatBytes(state.usedBytes), state.items.size),
                    Modifier.weight(1f).testTag(DownloadsTags.USED),
                    style = MaterialTheme.typography.titleSmall,
                )
                TextButton(onClick = actions.onCheck, enabled = !state.checking) { Text(stringResource(R.string.downloads_check)) }
                TextButton(
                    onClick = { confirmAll = true },
                    enabled = state.items.isNotEmpty(),
                    modifier = Modifier.testTag(DownloadsTags.DELETE_ALL),
                ) { Text(stringResource(R.string.downloads_delete_all)) }
            }
            if (state.checking) LinearProgressIndicator(Modifier.fillMaxWidth().padding(horizontal = 16.dp))
            state.checkedChanged?.let {
                Text(
                    stringResource(if (it == 0) R.string.downloads_check_none else R.string.downloads_check_changed, it),
                    Modifier.padding(horizontal = 16.dp),
                    style = MaterialTheme.typography.bodySmall,
                )
            }
        }
        if (state.items.isEmpty()) {
            item { MessageState(stringResource(R.string.downloads_empty), stringResource(R.string.downloads_empty_body)) }
        }
        items(state.items, key = { it.itemId }) { row -> DownloadRow(row, coverUrl(row), actions) }
    }
    if (confirmAll) {
        AlertDialog(
            onDismissRequest = { confirmAll = false },
            title = { Text(stringResource(R.string.downloads_delete_all_title)) },
            text = { Text(stringResource(R.string.downloads_delete_all_body, formatBytes(state.usedBytes))) },
            confirmButton = {
                TextButton(
                    onClick = {
                        confirmAll = false
                        actions.onDeleteAll()
                    },
                    modifier = Modifier.testTag(DownloadsTags.DELETE_ALL_CONFIRM),
                ) { Text(stringResource(R.string.downloads_delete_all)) }
            },
            dismissButton = { TextButton(onClick = { confirmAll = false }) { Text(stringResource(R.string.cancel)) } },
        )
    }
}

@Composable
private fun DownloadRow(
    row: DownloadEntity,
    cover: String?,
    actions: DownloadsActions,
) {
    Card(
        onClick = { if (row.state == DownloadState.COMPLETE) actions.onOpen(row) },
        modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp).testTag(DownloadsTags.row(row.itemId)),
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainer),
    ) {
        Row(Modifier.padding(12.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            CoverImage(cover, row.title, Modifier.width(56.dp).aspectRatio(CoverAspect))
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(row.title, style = MaterialTheme.typography.titleSmall, maxLines = 2)
                row.subtitle?.let { Text(it, style = MaterialTheme.typography.bodySmall, maxLines = 1) }
                Text(
                    when (row.state) {
                        DownloadState.COMPLETE -> stringResource(R.string.download_done, formatBytes(row.bytes))
                        DownloadState.FAILED -> stringResource(R.string.download_failed, downloadErrorText(row.error))
                        DownloadState.RUNNING -> downloadProgressText(row)
                        else -> queuedText(row)
                    },
                    style = MaterialTheme.typography.bodySmall,
                    color = if (row.state ==
                        DownloadState.FAILED
                    ) {
                        MaterialTheme.colorScheme.error
                    } else {
                        MaterialTheme.colorScheme.onSurfaceVariant
                    },
                )
                if (row.state == DownloadState.RUNNING && row.totalBytes > 0) {
                    LinearProgressIndicator(
                        progress = { (row.bytes.toFloat() / row.totalBytes).coerceIn(0f, 1f) },
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
                Row {
                    if (row.state == DownloadState.FAILED) {
                        TextButton(onClick = { actions.onRetry(row.itemId) }) { Text(stringResource(R.string.retry)) }
                    }
                    TextButton(onClick = { actions.onDelete(row.itemId) }, modifier = Modifier.testTag(DownloadsTags.delete(row.itemId))) {
                        Text(stringResource(if (row.state == DownloadState.COMPLETE) R.string.download_remove else R.string.cancel))
                    }
                }
            }
        }
    }
}

@Composable
private fun SettingsCard(
    settings: DownloadSettings,
    actions: DownloadsActions,
) {
    Card(
        Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp),
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainer),
    ) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text(stringResource(R.string.downloads_wifi_only), style = MaterialTheme.typography.bodyLarge)
                    Text(stringResource(R.string.downloads_wifi_only_hint), style = MaterialTheme.typography.bodySmall)
                }
                Switch(checked = settings.wifiOnly, onCheckedChange = actions.onWifiOnly, modifier = Modifier.testTag(DownloadsTags.WIFI))
            }
            HorizontalDivider()
            Choice(
                label = stringResource(R.string.downloads_limit),
                current =
                    if (settings.limitBytes <= 0) {
                        stringResource(R.string.downloads_no_limit)
                    } else {
                        formatBytes(settings.limitBytes)
                    },
                options =
                    DownloadSettings.LIMITS_GB.map {
                        (if (it == 0) stringResource(R.string.downloads_no_limit) else "$it GB") to it
                    },
                onPick = actions.onLimitGb,
            )
            Choice(
                label = stringResource(R.string.downloads_comic_width),
                current =
                    if (settings.comicWidth == 0) {
                        stringResource(R.string.downloads_comic_original)
                    } else {
                        stringResource(R.string.downloads_comic_px, settings.comicWidth)
                    },
                options =
                    DownloadSettings.COMIC_WIDTHS.map {
                        (
                            if (it ==
                                0
                            ) {
                                stringResource(R.string.downloads_comic_original)
                            } else {
                                stringResource(R.string.downloads_comic_px, it)
                            }
                        ) to
                            it
                    },
                onPick = actions.onComicWidth,
            )
            Text(stringResource(R.string.downloads_comic_hint), style = MaterialTheme.typography.bodySmall)
        }
    }
}

@Composable
private fun Choice(
    label: String,
    current: String,
    options: List<Pair<String, Int>>,
    onPick: (Int) -> Unit,
) {
    var open by remember { mutableStateOf(false) }
    Row(verticalAlignment = Alignment.CenterVertically) {
        Text(label, Modifier.weight(1f), style = MaterialTheme.typography.bodyLarge)
        Box {
            OutlinedButton(onClick = { open = true }) { Text(current) }
            DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
                options.forEach { (text, value) ->
                    DropdownMenuItem(
                        text = { Text(text) },
                        onClick = {
                            open = false
                            onPick(value)
                        },
                    )
                }
            }
        }
    }
}
