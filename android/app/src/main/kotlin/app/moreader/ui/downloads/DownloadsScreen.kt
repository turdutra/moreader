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
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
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
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.data.db.DownloadEntity
import app.moreader.data.db.PhoneBookEntity
import app.moreader.data.download.AfterFinish
import app.moreader.data.download.DownloadSettings
import app.moreader.data.download.DownloadSort
import app.moreader.data.download.DownloadState
import app.moreader.data.download.waitsItsTurn
import app.moreader.data.phone.LinkResult
import app.moreader.ui.common.CoverAspect
import app.moreader.ui.common.CoverImage
import app.moreader.ui.common.MessageState
import app.moreader.ui.common.formatBytes

object DownloadsTags {
    const val LIST = "downloads-list"
    const val WIFI = "downloads-wifi"
    const val DELETE_ALL = "downloads-delete-all"
    const val DELETE_ALL_CONFIRM = "downloads-delete-all-confirm"
    const val CHECK = "downloads-check"
    const val USED = "downloads-used"
    const val BAR = "downloads-bar"
    const val SORT = "downloads-sort"
    const val MORE = "downloads-more"
    const val REMOVE_FINISHED = "downloads-remove-finished"
    const val REMOVE_FINISHED_CONFIRM = "downloads-remove-finished-confirm"
    const val AFTER_FINISH = "downloads-after-finish"
    const val CHECK_PHONE = "downloads-check-phone"
    const val PHONE_REMOVE_CONFIRM = "downloads-phone-remove-confirm"

    fun phoneMenu(itemId: Long) = "downloads-phone-menu-$itemId"

    fun lookUp(itemId: Long) = "downloads-phone-look-up-$itemId"

    fun finished(itemId: Long) = "downloads-phone-finished-$itemId"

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
    val onSort: (DownloadSort) -> Unit,
    val onAfterFinish: (AfterFinish) -> Unit,
    val onRemoveFinished: () -> Unit,
    /** Books from the phone (ADR 0024). */
    val onPhoneFinished: (itemId: Long, finished: Boolean) -> Unit = { _, _ -> },
    val onLookUp: (itemId: Long) -> Unit = {},
    val onDismissLinkResult: () -> Unit = {},
    val onCheckPhoneBooks: (Boolean) -> Unit = {},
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
    var confirmFinished by remember { mutableStateOf(false) }
    var confirmPhone by remember { mutableStateOf<DownloadEntity?>(null) }
    LazyColumn(modifier.testTag(DownloadsTags.LIST), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        item { StorageBar(state) }
        item { SettingsCard(state.settings, actions) }
        item { background() }
        item {
            Row(Modifier.padding(horizontal = 16.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(
                    stringResource(R.string.downloads_count, state.items.size),
                    Modifier.weight(1f),
                    style = MaterialTheme.typography.titleSmall,
                )
                SortMenu(state.settings.sort, actions.onSort)
                MoreMenu(
                    state,
                    onCheck = actions.onCheck,
                    onRemoveFinished = { confirmFinished = true },
                    onRemoveAll = { confirmAll = true },
                )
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
        items(state.items, key = { it.itemId }) { row ->
            val phone = state.phoneBooks[row.itemId]
            if (phone != null) {
                PhoneRow(row, phone, coverUrl(row), actions, onRemove = { confirmPhone = row })
            } else {
                DownloadRow(row, waitsItsTurn(row, state.items), coverUrl(row), actions)
            }
        }
    }
    if (confirmAll) {
        ConfirmRemoval(
            title = stringResource(R.string.downloads_delete_all_title),
            body = stringResource(R.string.downloads_delete_all_body, formatBytes(state.downloadedBytes)),
            action = stringResource(R.string.downloads_delete_all),
            tag = DownloadsTags.DELETE_ALL_CONFIRM,
            onConfirm = actions.onDeleteAll,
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
            onConfirm = actions.onRemoveFinished,
            onDismiss = { confirmFinished = false },
        )
    }
    confirmPhone?.let { row ->
        ConfirmRemoval(
            title = stringResource(R.string.phone_remove_title),
            body = stringResource(R.string.phone_remove_body, row.title),
            action = stringResource(R.string.finished_remove),
            tag = DownloadsTags.PHONE_REMOVE_CONFIRM,
            onConfirm = { actions.onDelete(row.itemId) },
            onDismiss = { confirmPhone = null },
        )
    }
    state.linkResult?.let { LinkResultDialog(it, actions.onDismissLinkResult) }
}

@Composable
private fun LinkResultDialog(
    result: LinkResult,
    onDismiss: () -> Unit,
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        text = {
            Text(
                when (result) {
                    is LinkResult.Linked -> stringResource(R.string.phone_linked, result.title)
                    LinkResult.NotFound -> stringResource(R.string.phone_link_not_found)
                    LinkResult.Different -> stringResource(R.string.phone_link_different)
                    LinkResult.Offline -> stringResource(R.string.phone_link_offline)
                    LinkResult.Busy -> stringResource(R.string.phone_link_busy)
                    LinkResult.Failed -> stringResource(R.string.phone_link_failed)
                },
            )
        },
        confirmButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.ok)) } },
    )
}

/** A book added from this phone: always on the device; its own menu (server look-up, finished) and Remove. */
@Composable
private fun PhoneRow(
    row: DownloadEntity,
    book: PhoneBookEntity,
    cover: String?,
    actions: DownloadsActions,
    onRemove: () -> Unit,
) {
    var open by remember { mutableStateOf(false) }
    Card(
        onClick = { actions.onOpen(row) },
        modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp).testTag(DownloadsTags.row(row.itemId)),
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainer),
    ) {
        Row(Modifier.padding(12.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            CoverImage(cover, row.title, Modifier.width(56.dp).aspectRatio(CoverAspect))
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(row.title, style = MaterialTheme.typography.titleSmall, maxLines = 2)
                row.subtitle?.let { Text(it, style = MaterialTheme.typography.bodySmall, maxLines = 1) }
                val status = stringResource(R.string.phone_on_phone, formatBytes(row.bytes))
                val notes =
                    listOfNotNull(
                        status,
                        if (book.finished) stringResource(R.string.phone_finished) else null,
                        if (row.removeWhenClosed) stringResource(R.string.download_remove_on_close) else null,
                    )
                Text(
                    notes.joinToString("\n"),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                Row(verticalAlignment = Alignment.CenterVertically) {
                    TextButton(onClick = onRemove, modifier = Modifier.testTag(DownloadsTags.delete(row.itemId))) {
                        Text(stringResource(R.string.finished_remove))
                    }
                    Box {
                        IconButton(onClick = { open = true }, modifier = Modifier.testTag(DownloadsTags.phoneMenu(row.itemId))) {
                            Icon(Icons.Filled.MoreVert, contentDescription = stringResource(R.string.downloads_more))
                        }
                        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
                            DropdownMenuItem(
                                text = { Text(stringResource(R.string.phone_look_up)) },
                                modifier = Modifier.testTag(DownloadsTags.lookUp(row.itemId)),
                                onClick = {
                                    open = false
                                    actions.onLookUp(row.itemId)
                                },
                            )
                            DropdownMenuItem(
                                text = {
                                    Text(
                                        stringResource(if (book.finished) R.string.phone_mark_unfinished else R.string.phone_mark_finished),
                                    )
                                },
                                modifier = Modifier.testTag(DownloadsTags.finished(row.itemId)),
                                onClick = {
                                    open = false
                                    actions.onPhoneFinished(row.itemId, !book.finished)
                                },
                            )
                        }
                    }
                }
            }
        }
    }
}

/** What the downloads take, against the limit the user set, or against the room left on the phone. */
@Composable
private fun StorageBar(state: DownloadsState) {
    val limit = state.settings.limitBytes
    val whole = if (limit > 0) limit else state.usedBytes + state.freeBytes
    Column(Modifier.padding(start = 16.dp, end = 16.dp, top = 8.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Text(
            if (limit > 0) {
                stringResource(R.string.downloads_storage_limited, formatBytes(state.usedBytes), formatBytes(limit))
            } else {
                stringResource(R.string.downloads_storage_unlimited, formatBytes(state.usedBytes), formatBytes(state.freeBytes))
            },
            Modifier.testTag(DownloadsTags.USED),
            style = MaterialTheme.typography.titleMedium,
        )
        LinearProgressIndicator(
            progress = { if (whole > 0) (state.usedBytes.toFloat() / whole).coerceIn(0f, 1f) else 0f },
            modifier = Modifier.fillMaxWidth().testTag(DownloadsTags.BAR),
        )
    }
}

@Composable
private fun sortName(sort: DownloadSort): String =
    stringResource(
        when (sort) {
            DownloadSort.LastOpened -> R.string.downloads_sort_opened
            DownloadSort.Size -> R.string.downloads_sort_size
            DownloadSort.Title -> R.string.downloads_sort_title
        },
    )

@Composable
private fun SortMenu(
    current: DownloadSort,
    onSort: (DownloadSort) -> Unit,
) {
    var open by remember { mutableStateOf(false) }
    Box {
        TextButton(onClick = { open = true }, modifier = Modifier.testTag(DownloadsTags.SORT)) {
            Text(stringResource(R.string.downloads_sort, sortName(current)))
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            DownloadSort.entries.forEach { sort ->
                DropdownMenuItem(
                    text = { Text(sortName(sort)) },
                    onClick = {
                        open = false
                        onSort(sort)
                    },
                )
            }
        }
    }
}

@Composable
private fun MoreMenu(
    state: DownloadsState,
    onCheck: () -> Unit,
    onRemoveFinished: () -> Unit,
    onRemoveAll: () -> Unit,
) {
    var open by remember { mutableStateOf(false) }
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
            item(R.string.downloads_check, !state.checking, DownloadsTags.CHECK, onCheck)
            item(R.string.downloads_remove_finished, state.finished.isNotEmpty(), DownloadsTags.REMOVE_FINISHED, onRemoveFinished)
            item(R.string.downloads_delete_all, state.items.size > state.phoneBooks.size, DownloadsTags.DELETE_ALL, onRemoveAll)
        }
    }
}

@Composable
private fun ConfirmRemoval(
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

@Composable
private fun DownloadRow(
    row: DownloadEntity,
    waitsItsTurn: Boolean,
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
                        DownloadState.COMPLETE -> {
                            stringResource(R.string.download_done, formatBytes(row.bytes)) +
                                if (row.removeWhenClosed) "\n" + stringResource(R.string.download_remove_on_close) else ""
                        }

                        DownloadState.FAILED -> {
                            stringResource(R.string.download_failed, downloadErrorText(row.error))
                        }

                        DownloadState.RUNNING -> {
                            downloadProgressText(row)
                        }

                        else -> {
                            if (waitsItsTurn) stringResource(R.string.download_waiting_turn) else queuedText(row)
                        }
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
            Row(verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text(stringResource(R.string.phone_check_setting), style = MaterialTheme.typography.bodyLarge)
                    Text(stringResource(R.string.phone_check_setting_hint), style = MaterialTheme.typography.bodySmall)
                }
                Switch(
                    checked = settings.checkPhoneBooks,
                    onCheckedChange = actions.onCheckPhoneBooks,
                    modifier = Modifier.testTag(DownloadsTags.CHECK_PHONE),
                )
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
            HorizontalDivider()
            val after =
                listOf(
                    stringResource(R.string.downloads_after_finish_ask),
                    stringResource(R.string.downloads_after_finish_remove),
                    stringResource(R.string.downloads_after_finish_keep),
                )
            Choice(
                label = stringResource(R.string.downloads_after_finish),
                current = after[settings.afterFinish.ordinal],
                options = after.mapIndexed { index, text -> text to index },
                onPick = { actions.onAfterFinish(AfterFinish.entries[it]) },
                modifier = Modifier.testTag(DownloadsTags.AFTER_FINISH),
            )
        }
    }
}

@Composable
private fun Choice(
    label: String,
    current: String,
    options: List<Pair<String, Int>>,
    onPick: (Int) -> Unit,
    modifier: Modifier = Modifier,
) {
    var open by remember { mutableStateOf(false) }
    Row(verticalAlignment = Alignment.CenterVertically) {
        Text(label, Modifier.weight(1f), style = MaterialTheme.typography.bodyLarge)
        Box {
            OutlinedButton(onClick = { open = true }, modifier = modifier) { Text(current) }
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
