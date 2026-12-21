package app.moreader.ui.downloads

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.LifecycleResumeEffect
import app.moreader.R
import app.moreader.data.db.DownloadEntity
import app.moreader.data.db.PhoneBookEntity
import app.moreader.data.download.DownloadManager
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
    const val BLOCKED = "downloads-blocked"
    const val BLOCKED_DISMISS = "downloads-blocked-dismiss"
    const val GEAR = "downloads-gear"
    const val CHECK_PHONE = "downloads-check-phone"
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
    const val PHONE_REMOVE_CONFIRM = "downloads-phone-remove-confirm"

    fun phoneMenu(itemId: Long) = "downloads-phone-menu-$itemId"

    fun lookUp(itemId: Long) = "downloads-phone-look-up-$itemId"

    fun finished(itemId: Long) = "downloads-phone-finished-$itemId"

    fun row(itemId: Long) = "downloads-row-$itemId"

    fun delete(itemId: Long) = "downloads-delete-$itemId"
}

class DownloadsActions(
    val onDelete: (Long) -> Unit,
    val onRetry: (Long) -> Unit,
    val onOpen: (DownloadEntity) -> Unit,
    val onSort: (DownloadSort) -> Unit,
    /** Books from the phone (ADR 0024). */
    val onPhoneFinished: (itemId: Long, finished: Boolean) -> Unit = { _, _ -> },
    val onLookUp: (itemId: Long) -> Unit = {},
    val onDismissLinkResult: () -> Unit = {},
    val onDismissCheck: () -> Unit = {},
    val onOpenSettings: () -> Unit = {},
)

/**
 * What is on this device for offline use: the books, under one row with the storage and the sort order. Settings have
 * their own screen ([DownloadSettingsScreen]) and the actions on everything are in the top bar ([DownloadsTopActions]).
 */
@Composable
fun DownloadsScreen(
    state: DownloadsState,
    coverUrl: (DownloadEntity) -> String?,
    actions: DownloadsActions,
    modifier: Modifier = Modifier,
    backgroundRestricted: Boolean = rememberBackgroundRestricted(),
) {
    var confirmPhone by remember { mutableStateOf<DownloadEntity?>(null) }
    var dismissed by rememberSaveable { mutableStateOf<String?>(null) }
    val blocked = blockedBy(state, backgroundRestricted)?.takeIf { it.name != dismissed }
    LazyColumn(modifier.testTag(DownloadsTags.LIST), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        item { Header(state, actions.onSort) }
        blocked?.let { reason ->
            item { BlockedLine(reason, onOpen = actions.onOpenSettings, onDismiss = { dismissed = reason.name }) }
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
    state.checkedChanged?.let { changed ->
        AlertDialog(
            onDismissRequest = actions.onDismissCheck,
            text = {
                Text(
                    if (changed == 0) {
                        stringResource(R.string.downloads_check_none)
                    } else {
                        stringResource(R.string.downloads_check_changed, changed)
                    },
                )
            },
            confirmButton = { TextButton(onClick = actions.onDismissCheck) { Text(stringResource(R.string.ok)) } },
        )
    }
}

@Composable
internal fun LinkResultDialog(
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
                    LinkResult.NoSpace -> stringResource(R.string.phone_problem_no_space)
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

/**
 * The one row above the books: what the downloads take (against the limit the user set, or the room left on the phone)
 * as a thin bar with its words, and the sort order.
 */
@Composable
private fun Header(
    state: DownloadsState,
    onSort: (DownloadSort) -> Unit,
) {
    val limit = state.settings.limitBytes
    val whole = if (limit > 0) limit else state.usedBytes + state.freeBytes
    Row(Modifier.padding(start = 16.dp, end = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(
                if (limit > 0) {
                    stringResource(R.string.downloads_storage_limited, formatBytes(state.usedBytes), formatBytes(limit))
                } else {
                    stringResource(R.string.downloads_storage_unlimited, formatBytes(state.usedBytes), formatBytes(state.freeBytes))
                },
                Modifier.testTag(DownloadsTags.USED),
                style = MaterialTheme.typography.bodySmall,
            )
            val bar = Modifier.fillMaxWidth().height(2.dp).testTag(DownloadsTags.BAR)
            if (state.checking) {
                LinearProgressIndicator(bar)
            } else {
                LinearProgressIndicator(
                    progress = { if (whole > 0) (state.usedBytes.toFloat() / whole).coerceIn(0f, 1f) else 0f },
                    modifier = bar,
                )
            }
        }
        SortMenu(state.settings.sort, onSort)
    }
}

/** What stops downloads right now. */
enum class DownloadsBlocked {
    StorageFull,
    WaitingForWifi,
    Restricted,
}

/** What the line above the books says, or null when nothing is stopping downloads. */
fun blockedBy(
    state: DownloadsState,
    backgroundRestricted: Boolean,
): DownloadsBlocked? {
    val unfinished = state.items.filter { it.state == DownloadState.QUEUED || it.state == DownloadState.RUNNING }
    val limit = state.settings.limitBytes
    return when {
        limit > 0 && state.usedBytes >= limit -> DownloadsBlocked.StorageFull
        unfinished.isEmpty() -> null
        state.freeBytes < DownloadManager.MIN_FREE_BYTES -> DownloadsBlocked.StorageFull
        unfinished.any { it.error == DownloadState.WAITING_FOR_WIFI } -> DownloadsBlocked.WaitingForWifi
        backgroundRestricted -> DownloadsBlocked.Restricted
        else -> null
    }
}

/** Whether the system restricts the app in the background (the user's own setting, Android 9+). */
@Composable
fun rememberBackgroundRestricted(): Boolean {
    val context = LocalContext.current
    var restricted by remember { mutableStateOf(isBackgroundRestricted(context)) }
    // Back from the system settings, the answer may be different.
    LifecycleResumeEffect(context) {
        restricted = isBackgroundRestricted(context)
        onPauseOrDispose {}
    }
    return restricted
}

@Composable
private fun BlockedLine(
    reason: DownloadsBlocked,
    onOpen: () -> Unit,
    onDismiss: () -> Unit,
) {
    Surface(
        color = MaterialTheme.colorScheme.secondaryContainer,
        shape = MaterialTheme.shapes.small,
        modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(
                stringResource(
                    when (reason) {
                        DownloadsBlocked.StorageFull -> R.string.downloads_blocked_storage
                        DownloadsBlocked.WaitingForWifi -> R.string.downloads_blocked_wifi
                        DownloadsBlocked.Restricted -> R.string.downloads_blocked_background
                    },
                ),
                Modifier
                    .weight(1f)
                    .testTag(DownloadsTags.BLOCKED)
                    .clickable(onClick = onOpen)
                    .padding(12.dp),
                style = MaterialTheme.typography.bodyMedium,
            )
            IconButton(onClick = onDismiss, modifier = Modifier.testTag(DownloadsTags.BLOCKED_DISMISS)) {
                Icon(Icons.Filled.Close, contentDescription = stringResource(R.string.downloads_blocked_dismiss))
            }
        }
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
