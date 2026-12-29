package app.moreader.ui.library

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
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
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.SnackbarResult
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.toggleableState
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.data.library.ShelfLibrary
import app.moreader.data.repo.toLoadError
import app.moreader.data.sync.FolderException
import app.moreader.ui.common.LocalOffline
import app.moreader.ui.common.LocalShelved
import app.moreader.ui.common.message
import app.moreader.ui.folders.treeOf
import app.moreader.ui.shelves.ShelfPickerSheet

object SelectionTags {
    const val MENU = "selection-menu"
    const val SELECT = "selection-select"
    const val SELECT_ALL = "selection-select-all"
    const val ADD_TO_FOLDER = "selection-add-to-folder"
    const val REMOVE_FROM_SHELF = "selection-remove-from-shelf"
    const val DOWNLOAD_ALL = "selection-download-all"
    const val HIDE = "selection-hide"
    const val UNHIDE = "selection-unhide"
    const val CLEAR = "selection-clear"
    const val LINE = "selection-line"
    const val END = "selection-end"
    const val CONFIRM = "selection-confirm"

    fun folder(id: Long) = "selection-folder-$id"

    fun mark(id: Long) = "selection-mark-$id"

    fun seriesMark(seriesId: Long) = "selection-mark-series-$seriesId"
}

/** What the cards of a grid need of the selection; null on a grid with no selecting. */
class CardSelection(
    val active: Boolean,
    val ids: Set<Long>,
    /** The books each series card stands for, where known (ADR 0034). */
    val series: Map<Long, List<Long>> = emptyMap(),
    val onToggleSeries: (Long) -> Unit = {},
    /** A series card is on screen while selecting and its books are not known. */
    val onNeedSeries: (Long) -> Unit = {},
    val onToggle: (Long) -> Unit,
)

/**
 * A card that a long press selects and that, while selecting, a tap selects or deselects instead of opening. TalkBack
 * gets "Select" as the long-press action and, while selecting, whether the card is selected.
 */
@Composable
internal fun Modifier.selectableCard(
    id: Long,
    selection: CardSelection?,
    onOpen: () -> Unit,
): Modifier {
    if (selection == null) return clickable(onClick = onOpen)
    val clicks = selectClicks(selection.active, { selection.onToggle(id) }, onOpen)
    return if (selection.active) clicks.semantics { selected = id in selection.ids } else clicks
}

/** As [selectableCard] for a series card, which may be selected in part. */
@Composable
internal fun Modifier.selectableSeries(
    seriesId: Long,
    selection: CardSelection?,
    onOpen: () -> Unit,
): Modifier {
    if (selection == null) return clickable(onClick = onOpen)
    val clicks = selectClicks(selection.active, { selection.onToggleSeries(seriesId) }, onOpen)
    if (!selection.active) return clicks
    val state = seriesState(seriesId, selection)
    return clicks.semantics { toggleableState = state }
}

internal fun seriesState(
    seriesId: Long,
    selection: CardSelection,
): ToggleableState {
    val books = selection.series[seriesId].orEmpty()
    return when {
        books.none { it in selection.ids } -> ToggleableState.Off
        books.all { it in selection.ids } -> ToggleableState.On
        else -> ToggleableState.Indeterminate
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun Modifier.selectClicks(
    active: Boolean,
    onToggle: () -> Unit,
    onOpen: () -> Unit,
): Modifier {
    val haptics = LocalHapticFeedback.current
    val label = stringResource(R.string.sel_select)
    return combinedClickable(
        onClick = { if (active) onToggle() else onOpen() },
        onLongClickLabel = label,
        onLongClick = {
            haptics.performHapticFeedback(HapticFeedbackType.LongPress)
            onToggle()
        },
    )
}

/** The circle at the top left of a cover while selecting: filled and ticked when selected. */
@Composable
internal fun SelectionMark(
    id: Long,
    selection: CardSelection?,
    modifier: Modifier = Modifier,
) {
    if (selection == null || !selection.active) return
    Mark(if (id in selection.ids) ToggleableState.On else ToggleableState.Off, SelectionTags.mark(id), modifier)
}

/** The same on a series card; a dash when only some of its books are selected. */
@Composable
internal fun SeriesSelectionMark(
    seriesId: Long,
    selection: CardSelection?,
    modifier: Modifier = Modifier,
) {
    if (selection == null || !selection.active) return
    val known = seriesId in selection.series
    LaunchedEffect(seriesId, known) { if (!known) selection.onNeedSeries(seriesId) }
    Mark(seriesState(seriesId, selection), SelectionTags.seriesMark(seriesId), modifier)
}

@Composable
private fun Mark(
    state: ToggleableState,
    tag: String,
    modifier: Modifier,
) {
    val on = state != ToggleableState.Off
    val shape = CircleShape
    Box(
        modifier
            .padding(6.dp)
            .size(24.dp)
            .background(if (on) MaterialTheme.colorScheme.primary else Color.Black.copy(alpha = 0.45f), shape)
            .border(2.dp, if (on) MaterialTheme.colorScheme.onPrimary else Color.White, shape)
            .testTag(tag),
        contentAlignment = Alignment.Center,
    ) {
        if (state == ToggleableState.On) {
            Icon(Icons.Filled.Check, contentDescription = null, tint = MaterialTheme.colorScheme.onPrimary)
        } else if (state == ToggleableState.Indeterminate) {
            Box(Modifier.size(width = 10.dp, height = 2.dp).background(MaterialTheme.colorScheme.onPrimary))
        }
    }
}

/** The ⋮ at the end of the search row, in Books and in Series. */
@Composable
fun SelectionMenu(
    selection: Selection,
    matchCount: Int?,
    canUnhide: Boolean,
    busy: Boolean,
    onOpen: () -> Unit,
    onSelect: () -> Unit,
    onSelectAll: () -> Unit,
    onAddToFolder: () -> Unit,
    onHide: () -> Unit,
    onUnhide: () -> Unit,
    onClear: () -> Unit,
    /** Set while the Library is filtered by one shelf (ADR 0036). */
    onRemoveFromShelf: (() -> Unit)? = null,
    /** "Download all" of that shelf, while nothing is selected; it needs the server. */
    onDownloadAll: (() -> Unit)? = null,
    /** "Add books from this phone"; null where books cannot be added. */
    onAddBooks: (() -> Unit)? = null,
) {
    var open by remember { mutableStateOf(false) }

    @Composable
    fun entry(
        text: String,
        tag: String,
        enabled: Boolean = true,
        action: () -> Unit,
    ) = DropdownMenuItem(
        text = { Text(text) },
        enabled = enabled,
        onClick = {
            open = false
            action()
        },
        modifier = Modifier.testTag(tag),
    )

    Box {
        IconButton(
            onClick = {
                open = true
                onOpen()
            },
            modifier = Modifier.testTag(SelectionTags.MENU),
        ) {
            Icon(Icons.Filled.MoreVert, contentDescription = stringResource(R.string.sel_more))
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            val any = selection.ids.isNotEmpty()
            val all = matchCount?.let { stringResource(R.string.sel_all_count, it.toString()) } ?: stringResource(R.string.sel_all)
            if (any) {
                val add = if (LocalShelved.current) R.string.shelf_add_to else R.string.sel_add_to_folder
                entry(stringResource(add), SelectionTags.ADD_TO_FOLDER, !busy, onAddToFolder)
                if (onRemoveFromShelf != null) {
                    entry(stringResource(R.string.shelf_remove_from), SelectionTags.REMOVE_FROM_SHELF, !busy, onRemoveFromShelf)
                }
                entry(stringResource(R.string.sel_hide), SelectionTags.HIDE, !busy, onHide)
                if (canUnhide) entry(stringResource(R.string.sel_unhide), SelectionTags.UNHIDE, !busy, onUnhide)
                entry(all, SelectionTags.SELECT_ALL, action = onSelectAll)
                entry(stringResource(R.string.sel_clear), SelectionTags.CLEAR, action = onClear)
            } else {
                if (onDownloadAll != null) {
                    val online = !LocalOffline.current
                    entry(stringResource(R.string.folder_download_all), SelectionTags.DOWNLOAD_ALL, online, onDownloadAll)
                }
                entry(stringResource(R.string.sel_select), SelectionTags.SELECT, action = onSelect)
                entry(all, SelectionTags.SELECT_ALL, action = onSelectAll)
            }
            if (onAddBooks != null) entry(stringResource(R.string.phone_add), LibraryTags.ADD_BOOKS, action = onAddBooks)
        }
    }
}

/** "12 selected" with ✕. */
@Composable
fun SelectionLine(
    selection: Selection,
    onEnd: () -> Unit,
    modifier: Modifier = Modifier,
) {
    if (!selection.active) return
    val count = selection.ids.size
    Row(
        modifier.fillMaxWidth().padding(start = 16.dp, end = 8.dp).testTag(SelectionTags.LINE),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text(
            if (selection.view == LibraryView.Series) {
                pluralStringResource(R.plurals.sel_series_selected, count, count)
            } else {
                stringResource(R.string.sel_selected, count.toString())
            },
            style = MaterialTheme.typography.titleSmall,
            modifier = Modifier.weight(1f),
        )
        IconButton(onClick = onEnd, modifier = Modifier.testTag(SelectionTags.END)) {
            Icon(Icons.Filled.Close, contentDescription = stringResource(R.string.sel_clear))
        }
    }
}

/** The confirmation before hiding more than one book, and the folder to add to. */
@Composable
fun SelectionDialogs(
    dialog: SelectionDialog?,
    onConfirmHide: () -> Unit,
    onFolder: (app.moreader.data.sync.Folder) -> Unit,
    onDismiss: () -> Unit,
    /** With shelves (ADR 0036): a shelf by its path, and a new one. */
    onShelf: (app.moreader.data.sync.Folder, name: String) -> Unit = { folder, _ -> onFolder(folder) },
    onNewShelf: (String) -> Unit = {},
) {
    when (dialog) {
        null -> {}

        is SelectionDialog.ConfirmHide -> {
            val count = dialog.workIds.size
            AlertDialog(
                onDismissRequest = onDismiss,
                title = { Text(pluralStringResource(R.plurals.sel_hide_title, count, count)) },
                text = { Text(stringResource(R.string.sel_hide_body)) },
                confirmButton = {
                    TextButton(onClick = onConfirmHide, modifier = Modifier.testTag(SelectionTags.CONFIRM)) {
                        Text(stringResource(R.string.sel_hide))
                    }
                },
                dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.cancel)) } },
            )
        }

        is SelectionDialog.ChooseFolder -> {
            if (LocalShelved.current) {
                val shelves = remember(dialog) { ShelfLibrary.shelvesOf(dialog.folders) }
                ShelfPickerSheet(
                    stringResource(R.string.shelf_add_to_title),
                    shelves,
                    ticked = null,
                    onPick = { shelf, _ -> dialog.folders.firstOrNull { it.id == shelf.id }?.let { onShelf(it, shelf.name) } },
                    onNew = onNewShelf,
                    onDismiss = onDismiss,
                )
                return
            }
            AlertDialog(
                onDismissRequest = onDismiss,
                title = { Text(stringResource(R.string.sel_add_to_folder)) },
                text = {
                    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        val count = dialog.workIds.size
                        Text(pluralStringResource(R.plurals.sel_books, count, count))
                        if (dialog.folders.isEmpty()) {
                            Text(stringResource(R.string.personal_no_folders))
                        } else {
                            val rows = remember(dialog) { treeOf(dialog.folders) }
                            LazyColumn {
                                items(rows, key = { it.folder.id }) { row ->
                                    Text(
                                        row.folder.name,
                                        Modifier
                                            .fillMaxWidth()
                                            .testTag(SelectionTags.folder(row.folder.id))
                                            .clickable { onFolder(row.folder) }
                                            .padding(start = (16 * row.depth).dp, top = 12.dp, bottom = 12.dp),
                                    )
                                }
                            }
                        }
                    }
                },
                confirmButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.cancel)) } },
            )
        }
    }
}

/** What an action did, at the bottom of the Library, with Undo after hiding. */
@Composable
fun SelectionSnackbar(
    message: SelectionMessage?,
    onUndo: (SelectionMessage) -> Unit,
    onShown: (SelectionMessage) -> Unit,
    modifier: Modifier = Modifier,
) {
    val host = remember { SnackbarHostState() }
    val resources = LocalContext.current.resources
    val undo = stringResource(R.string.sel_undo)
    val failure =
        message?.failure?.let { e ->
            if (e is FolderException) stringResource(e.textRes, *e.args.toTypedArray()) else e.toLoadError().message()
        }
    LaunchedEffect(message) {
        val shown = message ?: return@LaunchedEffect
        val lines =
            listOfNotNull(
                failure,
                resources.getQuantityString(R.plurals.sel_hidden, shown.hidden, shown.hidden).takeIf { shown.hidden > 0 },
                resources.getQuantityString(R.plurals.sel_shown, shown.shown, shown.shown).takeIf { shown.shown > 0 },
                shown.addedTo?.let { resources.getString(R.string.sel_added, it) },
                resources.getQuantityString(R.plurals.sel_skipped, shown.skipped, shown.skipped).takeIf { shown.skipped > 0 },
                resources.getString(R.string.sel_series_unknown).takeIf { shown.unknownSeries },
            )
        if (lines.isNotEmpty()) {
            val result =
                host.showSnackbar(
                    lines.joinToString("\n"),
                    actionLabel = undo.takeIf { shown.undo.isNotEmpty() },
                    duration = if (shown.undo.isNotEmpty() || shown.unknownSeries) SnackbarDuration.Long else SnackbarDuration.Short,
                )
            if (result == SnackbarResult.ActionPerformed) onUndo(shown)
        }
        onShown(shown)
    }
    SnackbarHost(host, modifier)
}
