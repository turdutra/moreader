package app.moreader.ui.trash

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.data.api.TrashEntryDto
import app.moreader.ui.common.MessageState
import app.moreader.ui.common.formatBytes
import app.moreader.ui.common.label
import app.moreader.ui.common.message
import java.text.DateFormat
import java.util.Date

object TrashTags {
    const val SCREEN = "trash-screen"
    const val MENU = "trash-menu"
    const val EMPTY_TRASH = "trash-empty-all"
    const val CONFIRM = "trash-confirm"

    fun menu(id: Long) = "trash-menu-$id"
}

private const val DAY_SECONDS = 86_400L

/** Whole days until [expiresAt] (Unix seconds), a started day counting. */
fun daysLeft(
    expiresAt: Long,
    now: Long,
): Int = ((expiresAt - now + DAY_SECONDS - 1) / DAY_SECONDS).coerceAtLeast(0).toInt()

/** The trash of every library (ADR 0030). */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun TrashScreen(
    state: TrashState,
    onBack: () -> Unit,
    onRefresh: () -> Unit,
    onRestore: (TrashEntryDto) -> Unit,
    onDeleteForever: (TrashEntryDto) -> Unit,
    onEmpty: () -> Unit,
    onNoticeShown: () -> Unit,
    now: Long = System.currentTimeMillis() / 1000,
) {
    // The entry to delete for good, or EVERYTHING; null: no question open.
    var asking by rememberSaveable { mutableStateOf<Long?>(null) }
    val snackbar = remember { SnackbarHostState() }
    val resources = LocalResources.current
    val notice = state.notice
    LaunchedEffect(notice) {
        val text =
            when (notice) {
                is TrashNotice.Restored -> resources.getString(R.string.trash_restored, notice.title)
                is TrashNotice.Kept -> resources.getQuantityString(R.plurals.trash_empty_kept, notice.count, notice.count)
                null -> return@LaunchedEffect
            }
        snackbar.showSnackbar(text)
        onNoticeShown()
    }
    Scaffold(
        modifier = Modifier.testTag(TrashTags.SCREEN),
        containerColor = MaterialTheme.colorScheme.background,
        snackbarHost = { SnackbarHost(snackbar) },
        topBar = {
            TopAppBar(
                title = { Text(stringResource(R.string.trash_title)) },
                navigationIcon = {
                    IconButton(onClick = onBack) {
                        Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = stringResource(R.string.back))
                    }
                },
                actions = {
                    if (state.entries.any { it.canChange }) {
                        Menu(TrashTags.MENU) { close ->
                            DropdownMenuItem(
                                text = { Text(stringResource(R.string.trash_empty_action)) },
                                enabled = !state.busy,
                                onClick = {
                                    close()
                                    asking = EVERYTHING
                                },
                                modifier = Modifier.testTag(TrashTags.EMPTY_TRASH),
                            )
                        }
                    }
                },
            )
        },
    ) { padding ->
        Column(Modifier.padding(padding).fillMaxSize()) {
            if (state.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
            state.actionError?.let { ErrorLine(it.message()) }
            if (state.loaded) state.error?.let { ErrorLine(it.message()) }
            PullToRefreshBox(isRefreshing = state.loading, onRefresh = onRefresh, modifier = Modifier.fillMaxSize()) {
                when {
                    state.unsupported -> {
                        MessageState(stringResource(R.string.trash_unsupported), null)
                    }

                    !state.loaded && state.error != null -> {
                        MessageState(
                            title = stringResource(R.string.error_unexpected),
                            body = state.error.message(),
                            actionLabel = stringResource(R.string.retry),
                            onAction = onRefresh,
                        )
                    }

                    state.loaded && state.entries.isEmpty() -> {
                        MessageState(stringResource(R.string.trash_nothing), null)
                    }

                    else -> {
                        LazyColumn(Modifier.fillMaxSize()) {
                            if (state.entries.isNotEmpty()) {
                                item {
                                    Text(
                                        stringResource(R.string.trash_intro),
                                        style = MaterialTheme.typography.bodyMedium,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                        modifier = Modifier.padding(16.dp),
                                    )
                                }
                            }
                            items(state.entries, key = { it.id }) { entry ->
                                Entry(entry, now, state.busy, onRestore) { asking = entry.id }
                                HorizontalDivider()
                            }
                        }
                    }
                }
            }
        }
    }
    val asked = asking ?: return
    val entry = state.entries.firstOrNull { it.id == asked }
    if (asked != EVERYTHING && entry == null) return
    val deletable = state.entries.count { it.canChange }
    AlertDialog(
        onDismissRequest = { asking = null },
        title = {
            Text(
                if (entry == null) {
                    pluralStringResource(R.plurals.trash_empty_title, deletable, deletable)
                } else {
                    stringResource(R.string.trash_delete_forever_title, entry.title)
                },
            )
        },
        text = { Text(stringResource(R.string.trash_delete_forever_body)) },
        confirmButton = {
            TextButton(
                onClick = {
                    asking = null
                    if (entry == null) onEmpty() else onDeleteForever(entry)
                },
                modifier = Modifier.testTag(TrashTags.CONFIRM),
            ) {
                Text(
                    stringResource(if (entry == null) R.string.trash_empty_action else R.string.trash_delete_forever),
                    color = MaterialTheme.colorScheme.error,
                )
            }
        },
        dismissButton = { TextButton(onClick = { asking = null }) { Text(stringResource(R.string.cancel)) } },
    )
}

/** No entry has this id. */
private const val EVERYTHING = -1L

@Composable
private fun ErrorLine(text: String) {
    Text(
        text,
        style = MaterialTheme.typography.bodySmall,
        color = MaterialTheme.colorScheme.error,
        modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
    )
}

@Composable
private fun Entry(
    entry: TrashEntryDto,
    now: Long,
    busy: Boolean,
    onRestore: (TrashEntryDto) -> Unit,
    onAskDelete: () -> Unit,
) {
    Row(Modifier.fillMaxWidth().padding(start = 16.dp, top = 8.dp, bottom = 8.dp)) {
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(entry.title, style = MaterialTheme.typography.titleSmall)
            val about = listOfNotNull(entry.kind?.label(), entry.library, formatBytes(entry.size))
            Line(about.joinToString(" · "))
            val name = entry.deletedBy ?: stringResource(R.string.detail_identified_deleted_user)
            val day = DateFormat.getDateInstance(DateFormat.MEDIUM).format(Date(entry.deletedAt * 1_000))
            Line(stringResource(R.string.trash_deleted_by, name) + " · " + day)
            if (entry.canChange) {
                val days = daysLeft(entry.expiresAt, now)
                Line(pluralStringResource(R.plurals.trash_days_left, days, days))
            } else {
                Line(stringResource(R.string.trash_locked))
            }
        }
        if (entry.canChange) {
            Menu(TrashTags.menu(entry.id)) { close ->
                DropdownMenuItem(
                    text = { Text(stringResource(R.string.trash_restore)) },
                    enabled = !busy,
                    onClick = {
                        close()
                        onRestore(entry)
                    },
                )
                DropdownMenuItem(
                    text = { Text(stringResource(R.string.trash_delete_forever)) },
                    enabled = !busy,
                    onClick = {
                        close()
                        onAskDelete()
                    },
                )
            }
        }
    }
}

@Composable
private fun Line(text: String) {
    Text(text, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
}

@Composable
private fun Menu(
    tag: String,
    entries: @Composable (close: () -> Unit) -> Unit,
) {
    var open by remember { mutableStateOf(false) }
    Box {
        IconButton(onClick = { open = true }, modifier = Modifier.testTag(tag)) {
            Icon(Icons.Filled.MoreVert, contentDescription = stringResource(R.string.gear_menu))
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) { entries { open = false } }
    }
}
