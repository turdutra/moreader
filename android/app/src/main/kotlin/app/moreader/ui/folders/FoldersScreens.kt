package app.moreader.ui.folders

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.AssistChip
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FloatingActionButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.data.model.WorkSummary
import app.moreader.data.sync.Folder
import app.moreader.data.sync.FolderException
import app.moreader.ui.common.CoverAspect
import app.moreader.ui.common.CoverImage
import app.moreader.ui.common.MessageState
import app.moreader.ui.common.OfflineLine
import app.moreader.ui.common.notOnPhone
import app.moreader.ui.phone.CopyBadge

object FolderTags {
    const val LIST = "folders-list"
    const val NEW = "folders-new"
    const val NAME = "folders-name"
    const val CONFIRM = "folders-confirm"
    const val WORKS = "folder-works"
    const val DOWNLOAD_ALL = "folder-download-all"

    fun row(id: Long) = "folder-row-$id"

    fun rules(id: Long) = "folder-rules-$id"

    fun menu(id: Long) = "folder-menu-$id"

    fun work(id: Long) = "folder-work-$id"

    fun up(id: Long) = "folder-up-$id"

    fun down(id: Long) = "folder-down-$id"

    fun remove(id: Long) = "folder-remove-$id"
}

class FoldersActions(
    val onOpen: (Long) -> Unit,
    val onCreate: (name: String, parentId: Long?, readingList: Boolean) -> Unit,
    val onRename: (Long, String) -> Unit,
    val onMove: (Long, Long?) -> Unit,
    val onDelete: (Long) -> Unit,
    val onDismissMessage: () -> Unit,
)

private sealed interface Dialog {
    data class Create(
        val parentId: Long?,
    ) : Dialog

    data class Rename(
        val folder: Folder,
    ) : Dialog

    data class Move(
        val folder: Folder,
    ) : Dialog

    data class Delete(
        val folder: Folder,
    ) : Dialog
}

/** The folder tree (ADR 0014): open, create, rename, move, delete. Works offline: the changes go out when there is a network. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun FoldersScreen(
    state: FoldersState,
    actions: FoldersActions,
    modifier: Modifier = Modifier,
    /** False where the Library draws the top of the screen itself. */
    showTitle: Boolean = true,
    /** The search of the Folders view: folders whose name has these words. */
    query: String = "",
    /** With a chip on, how many of each folder's books it leaves; a folder with none is greyed, not removed. */
    counts: Map<Long, Int>? = null,
) {
    var dialog by remember { mutableStateOf<Dialog?>(null) }
    Scaffold(
        modifier = modifier,
        containerColor = MaterialTheme.colorScheme.background,
        topBar = { if (showTitle) TopAppBar(title = { Text(stringResource(R.string.tab_folders)) }) },
        floatingActionButton = {
            FloatingActionButton(onClick = { dialog = Dialog.Create(null) }, modifier = Modifier.testTag(FolderTags.NEW)) {
                Icon(Icons.Filled.Add, contentDescription = stringResource(R.string.folder_new))
            }
        },
    ) { padding ->
        Column(Modifier.padding(padding).fillMaxSize()) {
            state.message?.let { Refusal(it) }
            val words = query.trim()
            val rows =
                if (words.isEmpty()) state.rows else state.rows.filter { it.folder.name.contains(words, ignoreCase = true) }
            if (state.rows.isEmpty()) {
                MessageState(stringResource(R.string.folders_empty), stringResource(R.string.folders_empty_body))
            } else if (rows.isEmpty()) {
                MessageState(stringResource(R.string.library_empty_search_title), stringResource(R.string.library_empty_search_body))
            } else {
                LazyColumn(Modifier.testTag(FolderTags.LIST)) {
                    items(rows, key = { it.folder.id }) { row ->
                        FolderItem(row, counts?.let { it[row.folder.id] ?: 0 }, onOpen = actions.onOpen, onMenu = { kind ->
                            dialog = kind(row.folder)
                        })
                    }
                }
            }
        }
    }
    when (val d = dialog) {
        null -> {
            Unit
        }

        is Dialog.Create -> {
            NameDialog(
                title = stringResource(R.string.folder_new),
                initial = "",
                withReadingList = true,
                onDismiss = { dialog = null },
                onConfirm = { name, list ->
                    actions.onCreate(name, d.parentId, list)
                    dialog = null
                },
            )
        }

        is Dialog.Rename -> {
            NameDialog(
                title = stringResource(R.string.folder_rename),
                initial = d.folder.name,
                withReadingList = false,
                onDismiss = { dialog = null },
                onConfirm = { name, _ ->
                    actions.onRename(d.folder.id, name)
                    dialog = null
                },
            )
        }

        is Dialog.Move -> {
            val targets = movableTargets(state.rows, d.folder.id)
            AlertDialog(
                onDismissRequest = { dialog = null },
                title = { Text(stringResource(R.string.folder_move_title, d.folder.name)) },
                text = {
                    LazyColumn {
                        item {
                            Text(
                                stringResource(R.string.folder_top_level),
                                Modifier
                                    .fillMaxWidth()
                                    .clickable {
                                        actions.onMove(d.folder.id, null)
                                        dialog = null
                                    }.padding(vertical = 12.dp),
                            )
                        }
                        items(targets, key = { it.folder.id }) { t ->
                            Text(
                                t.folder.name,
                                Modifier
                                    .fillMaxWidth()
                                    .clickable {
                                        actions.onMove(d.folder.id, t.folder.id)
                                        dialog = null
                                    }.padding(start = (16 * t.depth).dp, top = 12.dp, bottom = 12.dp),
                            )
                        }
                    }
                },
                confirmButton = {},
                dismissButton = { TextButton(onClick = { dialog = null }) { Text(stringResource(R.string.cancel)) } },
            )
        }

        is Dialog.Delete -> {
            AlertDialog(
                onDismissRequest = { dialog = null },
                title = { Text(stringResource(R.string.folder_delete_title, d.folder.name)) },
                text = { Text(stringResource(R.string.folder_delete_body)) },
                confirmButton = {
                    TextButton(onClick = {
                        actions.onDelete(d.folder.id)
                        dialog = null
                    }) { Text(stringResource(R.string.folder_delete)) }
                },
                dismissButton = { TextButton(onClick = { dialog = null }) { Text(stringResource(R.string.cancel)) } },
            )
        }
    }
}

@Composable
private fun FolderItem(
    row: FolderRow,
    /** How many books the chips leave here; null when no chip is on. */
    matched: Int?,
    onOpen: (Long) -> Unit,
    onMenu: (((Folder) -> Dialog)) -> Unit,
) {
    val folder = row.folder
    var menu by remember { mutableStateOf(false) }
    Row(
        Modifier
            .fillMaxWidth()
            .testTag(FolderTags.row(folder.id))
            .clickable { onOpen(folder.id) }
            .padding(start = (16 + 20 * row.depth).dp, end = 4.dp, top = 4.dp, bottom = 4.dp)
            .alpha(if (matched == 0) 0.45f else 1f),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(folder.name, style = MaterialTheme.typography.titleMedium)
            val details =
                listOfNotNull(
                    if (folder.ordered) stringResource(R.string.folder_reading_list) else null,
                    if (folder.smart) stringResource(R.string.folder_smart) else null,
                    matched?.let { pluralStringResource(R.plurals.folder_works, it, it) }
                        ?: folder.workCount.takeIf { !folder.smart }?.let { pluralStringResource(R.plurals.folder_works, it, it) },
                    if (folder.pending) stringResource(R.string.folder_pending) else null,
                )
            Text(
                details.joinToString(" · "),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            if (folder.smart) LockedRules(folder)
        }
        Box {
            IconButton(onClick = { menu = true }, modifier = Modifier.testTag(FolderTags.menu(folder.id))) {
                Icon(Icons.Filled.MoreVert, contentDescription = stringResource(R.string.folder_menu, folder.name))
            }
            DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                if (!folder.smart) {
                    DropdownMenuItem(text = { Text(stringResource(R.string.folder_new_inside)) }, onClick = {
                        menu = false
                        onMenu { Dialog.Create(it.id) }
                    })
                }
                DropdownMenuItem(text = { Text(stringResource(R.string.folder_rename)) }, onClick = {
                    menu = false
                    onMenu { Dialog.Rename(it) }
                })
                DropdownMenuItem(text = { Text(stringResource(R.string.folder_move)) }, onClick = {
                    menu = false
                    onMenu { Dialog.Move(it) }
                })
                DropdownMenuItem(text = { Text(stringResource(R.string.folder_delete)) }, onClick = {
                    menu = false
                    onMenu { Dialog.Delete(it) }
                })
            }
        }
    }
}

/** A smart folder's own rules: chips that show and cannot be switched off (the user's chips come on top). */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun LockedRules(folder: Folder) {
    val context = LocalContext.current
    val labels = remember(folder.filterJson, context) { ruleLabels(context, folder.filterJson) }
    if (labels.isEmpty()) return
    FlowRow(horizontalArrangement = Arrangement.spacedBy(4.dp), modifier = Modifier.testTag(FolderTags.rules(folder.id))) {
        labels.forEach { label ->
            AssistChip(onClick = {}, enabled = false, label = { Text(label, style = MaterialTheme.typography.labelSmall) })
        }
    }
}

@Composable
private fun NameDialog(
    title: String,
    initial: String,
    withReadingList: Boolean,
    onDismiss: () -> Unit,
    onConfirm: (String, Boolean) -> Unit,
) {
    var name by remember { mutableStateOf(initial) }
    var list by remember { mutableStateOf(false) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(title) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(
                    value = name,
                    onValueChange = { name = it },
                    singleLine = true,
                    label = { Text(stringResource(R.string.folder_name)) },
                    modifier = Modifier.testTag(FolderTags.NAME),
                )
                if (withReadingList) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Column(Modifier.weight(1f)) {
                            Text(stringResource(R.string.folder_reading_list))
                            Text(stringResource(R.string.folder_reading_list_hint), style = MaterialTheme.typography.bodySmall)
                        }
                        Switch(checked = list, onCheckedChange = { list = it })
                    }
                }
            }
        },
        confirmButton = {
            TextButton(onClick = { onConfirm(name, list) }, enabled = name.isNotBlank(), modifier = Modifier.testTag(FolderTags.CONFIRM)) {
                Text(stringResource(R.string.ok))
            }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.cancel)) } },
    )
}

/** Why a change could not be made. It goes with the next one that can. */
@Composable
private fun Refusal(why: FolderException) {
    Text(
        stringResource(why.textRes, *why.args.toTypedArray()),
        Modifier.padding(16.dp),
        color = MaterialTheme.colorScheme.error,
        style = MaterialTheme.typography.bodyMedium,
    )
}

/** One folder: its works in order; a reading list can be reordered. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun FolderScreen(
    state: FolderState,
    onBack: () -> Unit,
    onOpenWork: (Long) -> Unit,
    onRemove: (Long) -> Unit,
    onMove: (workId: Long, delta: Int) -> Unit,
    onDownloadAll: (() -> Unit)?,
    modifier: Modifier = Modifier,
) {
    Scaffold(
        modifier = modifier,
        containerColor = MaterialTheme.colorScheme.background,
        topBar = {
            TopAppBar(
                title = { Text(state.folder?.name.orEmpty()) },
                navigationIcon = {
                    IconButton(onClick = onBack) {
                        Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = stringResource(R.string.back))
                    }
                },
                actions = {
                    if (onDownloadAll != null && state.works.isNotEmpty()) {
                        TextButton(onClick = onDownloadAll, modifier = Modifier.testTag(FolderTags.DOWNLOAD_ALL)) {
                            Text(stringResource(R.string.folder_download_all))
                        }
                    }
                },
            )
        },
    ) { padding ->
        Column(Modifier.padding(padding).fillMaxSize()) {
            OfflineLine()
            state.message?.let { Refusal(it) }
            if (state.unknownWorks > 0) {
                Text(
                    pluralStringResource(R.plurals.folder_unknown_works, state.unknownWorks, state.unknownWorks),
                    Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
                    style = MaterialTheme.typography.bodySmall,
                )
            }
            if (state.works.isEmpty()) {
                MessageState(stringResource(R.string.folder_empty), stringResource(R.string.folder_empty_body))
            } else {
                LazyColumn(Modifier.testTag(FolderTags.WORKS)) {
                    items(state.works, key = { it.id }) { work ->
                        WorkLine(
                            work,
                            ordered = state.folder?.ordered == true,
                            removable = state.folder?.smart != true,
                            onOpenWork,
                            onRemove,
                            onMove,
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun WorkLine(
    work: WorkSummary,
    ordered: Boolean,
    removable: Boolean,
    onOpen: (Long) -> Unit,
    onRemove: (Long) -> Unit,
    onMove: (Long, Int) -> Unit,
) {
    val away = notOnPhone(work.id)
    Row(
        Modifier
            .fillMaxWidth()
            .testTag(
                FolderTags.work(work.id),
            ).clickable { onOpen(work.id) }
            .alpha(if (away) 0.4f else 1f)
            .padding(horizontal = 16.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Box {
            CoverImage(work.coverUrl, work.title, Modifier.width(44.dp).aspectRatio(CoverAspect))
            CopyBadge(work.id, Modifier.align(Alignment.TopEnd).padding(2.dp))
        }
        Column(Modifier.weight(1f)) {
            Text(work.title, style = MaterialTheme.typography.titleSmall, maxLines = 2)
            Text(
                if (away) stringResource(R.string.not_on_phone) else work.authorsLine,
                style = MaterialTheme.typography.bodySmall,
                maxLines = 1,
            )
        }
        if (ordered) {
            TextButton(onClick = { onMove(work.id, -1) }, modifier = Modifier.testTag(FolderTags.up(work.id))) { Text("↑") }
            TextButton(onClick = { onMove(work.id, 1) }, modifier = Modifier.testTag(FolderTags.down(work.id))) { Text("↓") }
        }
        if (removable) {
            TextButton(onClick = { onRemove(work.id) }, modifier = Modifier.testTag(FolderTags.remove(work.id))) {
                Text(stringResource(R.string.folder_remove_work))
            }
        }
    }
}
