package app.moreader.ui.library

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.KeyboardArrowUp
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.AssistChip
import androidx.compose.material3.Button
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.data.library.EBOOK_KINDS
import app.moreader.data.library.FilterOptions
import app.moreader.data.library.FilterStatus
import app.moreader.data.library.LibraryFilter
import app.moreader.data.library.SavedFilter
import app.moreader.data.library.ShelfChoice
import app.moreader.data.library.TagChoice
import app.moreader.data.library.asciiLower
import app.moreader.data.model.ItemKind
import app.moreader.ui.common.genreName
import java.text.Collator

/** What the sheet of a server with shelves can do besides ticking (ADR 0036). */
class ShelfSheetActions(
    val onApplySaved: (SavedFilter) -> Unit = {},
    val onSave: (name: String, LibraryFilter) -> Unit = { _, _ -> },
    val onRenameSaved: (Long, String) -> Unit = { _, _ -> },
    val onDeleteSaved: (Long) -> Unit = {},
    val onRenameShelf: (Long, String) -> Unit = { _, _ -> },
    val onShelfOrdered: (Long, Boolean) -> Unit = { _, _ -> },
    val onDeleteShelf: (Long) -> Unit = {},
    val onTagQuery: (String) -> Unit = {},
)

object ShelfFilterTags {
    const val EBOOK = "filter-format-ebook"
    const val SHELVES_MORE = "filter-shelves-more"
    const val SHELVES_EDIT = "filter-shelves-edit"
    const val GENRE_MORE = "filter-genre-more"
    const val TAGS_CHOOSE = "filter-tags-choose"
    const val TAG_FIND = "filter-tags-find"
    const val LANGUAGE_CHOOSE = "filter-language-choose"
    const val LOCATION_CHOOSE = "filter-location-choose"
    const val MENU = "filter-sheet-menu"
    const val SAVE = "filter-save"
    const val SAVE_NAME = "filter-save-name"
    const val SAVED_EDIT = "filter-saved-edit"
    const val DIALOG_OK = "filter-dialog-ok"
    const val RENAME_NAME = "filter-rename-name"
    const val ORDERED = "filter-shelf-ordered"

    fun shelf(id: Long) = "filter-shelf-$id"

    fun tag(tag: String) = "filter-tag-$tag"

    fun saved(id: Long) = "filter-saved-$id"

    fun rename(id: Long) = "filter-rename-$id"

    fun delete(id: Long) = "filter-delete-$id"
}

/** How many shelves and genres show before "More". */
private const val FEW = 3

/** How many tags an open group offers before something is typed. */
private const val MOST_TAGS = 12

private val STATUS_ORDER = listOf(FilterStatus.Reading, FilterStatus.NotStarted, FilterStatus.Finished, FilterStatus.Abandoned)

private enum class Editing { Shelves, Saved }

/**
 * The few of a long group that show while it is closed: what this reader filters by most on this phone, then what most
 * books have.
 */
internal fun <T> mostUsed(
    all: List<T>,
    uses: (T) -> Int,
    books: (T) -> Long,
): List<T> = all.sortedWith(compareByDescending<T> { uses(it) }.thenByDescending { books(it) })

/** The one list of filters (ADR 0036). What is ticked here counts only once a button says so. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun ShelfFilterContent(
    filter: LibraryFilter,
    options: FilterOptions,
    hasPhone: Boolean,
    canHide: Boolean,
    onApply: ((LibraryFilter) -> Unit)?,
    onMakeDefault: (LibraryFilter) -> Unit,
    actions: ShelfSheetActions,
    /** The tags that contain what was typed; null while nothing was. */
    foundTags: List<TagChoice>?,
    /** Saved filters are made by the server. */
    offline: Boolean,
    modifier: Modifier = Modifier,
) {
    var draft by rememberSaveable(stateSaver = FILTER_SAVER) { mutableStateOf(filter) }
    // What was ticked when the sheet opened: unticking one does not take it away.
    val kept = rememberSaveable { ArrayList(filter.shelves.map(FilterOptions::useKey) + filter.genres.map(FilterOptions::useKey)) }
    var editing by rememberSaveable { mutableStateOf<Editing?>(null) }
    var saving by rememberSaveable { mutableStateOf(false) }
    val byName = Collator.getInstance(LocalConfiguration.current.locales[0])

    fun <T> Set<T>.toggled(value: T) = if (value in this) this - value else this + value

    Column(modifier.fillMaxWidth().testTag(FilterTags.SHEET)) {
        Column(
            Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()).padding(horizontal = 16.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            if (options.saved.isNotEmpty() && onApply != null) {
                Header(stringResource(R.string.saved_filters)) {
                    EditButton(stringResource(R.string.saved_filter_edit), ShelfFilterTags.SAVED_EDIT) { editing = Editing.Saved }
                }
                Chips {
                    options.saved.forEach { saved ->
                        AssistChip(
                            onClick = { actions.onApplySaved(saved) },
                            label = { Text(saved.name) },
                            modifier = Modifier.testTag(ShelfFilterTags.saved(saved.id)),
                        )
                    }
                }
                Divider()
            }
            if (options.shelves.isNotEmpty()) {
                var open by rememberSaveable { mutableStateOf(false) }
                val most = mostUsed(options.shelves, { options.uses[FilterOptions.useKey(it.id)] ?: 0 }, { it.count.toLong() })
                val shown =
                    if (open) {
                        options.shelves.sortedWith(compareBy(byName) { it.name })
                    } else {
                        most.take(FEW) +
                            most.drop(FEW).filter { it.id in draft.shelves || FilterOptions.useKey(it.id) in kept }
                    }
                val hidden = options.shelves.size - shown.size
                Header(stringResource(R.string.shelves)) {
                    EditButton(stringResource(R.string.shelf_edit), ShelfFilterTags.SHELVES_EDIT) { editing = Editing.Shelves }
                    if (open || hidden > 0) {
                        Fold(
                            if (open) {
                                stringResource(
                                    R.string.filter_less,
                                )
                            } else {
                                stringResource(R.string.filter_more_count, hidden.toString())
                            },
                            open,
                            ShelfFilterTags.SHELVES_MORE,
                        ) { open = !open }
                    }
                }
                Chips {
                    shown.forEach { shelf ->
                        Tick(shelf.name, shelf.id in draft.shelves, ShelfFilterTags.shelf(shelf.id)) {
                            draft = draft.copy(shelves = draft.shelves.toggled(shelf.id))
                        }
                    }
                }
                Divider()
            }
            if (hasPhone) {
                Tick(stringResource(R.string.phone_chip), draft.onPhone, FilterTags.ON_PHONE) {
                    draft = draft.copy(onPhone = !draft.onPhone)
                }
                Divider()
            }
            Header(stringResource(R.string.filter_status_short))
            Chips {
                STATUS_ORDER.forEach { status ->
                    Tick(statusName(status), status in draft.statuses, FilterTags.status(status)) {
                        draft = draft.copy(statuses = draft.statuses.toggled(status))
                    }
                }
            }
            Divider()
            Header(stringResource(R.string.filter_format))
            Chips {
                val ebook = draft.formats.any { it in EBOOK_KINDS }
                Tick(stringResource(R.string.kind_ebook), ebook, ShelfFilterTags.EBOOK) {
                    draft = draft.copy(formats = if (ebook) draft.formats - EBOOK_KINDS else draft.formats + EBOOK_KINDS)
                }
                Tick(stringResource(R.string.kind_audio), ItemKind.Audio in draft.formats, FilterTags.format(ItemKind.Audio)) {
                    draft = draft.copy(formats = draft.formats.toggled(ItemKind.Audio))
                }
                Tick(stringResource(R.string.kind_comic), ItemKind.Comic in draft.formats, FilterTags.format(ItemKind.Comic)) {
                    draft = draft.copy(formats = draft.formats.toggled(ItemKind.Comic))
                }
            }

            val genres = options.genres.map { it.slug to it.count } +
                (draft.genres - options.genres.map { it.slug }.toSet()).map { it to 0L }
            if (genres.isNotEmpty()) {
                Divider()
                var open by rememberSaveable { mutableStateOf(false) }
                val most = mostUsed(genres, { options.uses[FilterOptions.useKey(it.first)] ?: 0 }, { it.second })
                val shown =
                    if (open) {
                        genres.map { it to genreName(it.first) }.sortedWith(compareBy(byName) { it.second }).map { it.first }
                    } else {
                        most.take(FEW) + most.drop(FEW).filter { it.first in draft.genres || FilterOptions.useKey(it.first) in kept }
                    }
                Header(stringResource(R.string.filter_genre)) {
                    if (open || shown.size < genres.size) {
                        Fold(
                            stringResource(if (open) R.string.filter_less else R.string.filter_more),
                            open,
                            ShelfFilterTags.GENRE_MORE,
                        ) { open = !open }
                    }
                }
                Chips {
                    shown.forEach { (slug, count) ->
                        Tick("${genreName(slug)} $count", slug in draft.genres, FilterTags.genre(slug)) {
                            draft = draft.copy(genres = draft.genres.toggled(slug))
                        }
                    }
                }
            }

            if (options.tags.isNotEmpty() || draft.tags.isNotEmpty()) {
                Divider()
                var open by rememberSaveable { mutableStateOf(false) }
                var typed by rememberSaveable { mutableStateOf("") }
                Header(stringResource(R.string.filter_tags)) {
                    Fold(
                        stringResource(if (open) R.string.filter_less else R.string.filter_choose),
                        open,
                        ShelfFilterTags.TAGS_CHOOSE,
                    ) { open = !open }
                }
                LaunchedEffect(open, typed) { actions.onTagQuery(if (open) typed else "") }
                if (open) {
                    OutlinedTextField(
                        value = typed,
                        onValueChange = { typed = it },
                        singleLine = true,
                        label = { Text(stringResource(R.string.tag_find)) },
                        modifier = Modifier.fillMaxWidth().testTag(ShelfFilterTags.TAG_FIND),
                    )
                }
                val offered =
                    if (!open) {
                        emptyList()
                    } else if (typed.isBlank()) {
                        options.tags.take(MOST_TAGS).map { it.tag }
                    } else {
                        foundTags?.map { it.tag }
                    }
                if (offered != null && offered.isEmpty() && open) {
                    Text(stringResource(R.string.tag_none_found), style = MaterialTheme.typography.bodySmall)
                }
                val ticked = draft.tags.mapTo(HashSet(), ::asciiLower)
                // What is ticked is always there, whatever was typed.
                val others = offered.orEmpty().filterNot { asciiLower(it) in ticked }
                Chips {
                    (draft.tags.sorted() + others).forEach { tag ->
                        val on = asciiLower(tag) in ticked
                        Tick(tag, on, ShelfFilterTags.tag(tag)) {
                            draft =
                                draft.copy(
                                    tags =
                                        if (on) {
                                            draft.tags.filterNotTo(HashSet()) { asciiLower(it) == asciiLower(tag) }
                                        } else {
                                            draft.tags + tag
                                        },
                                )
                        }
                    }
                }
            }

            val languages = (options.languages + draft.languages).distinct()
            if (languages.isNotEmpty()) {
                Divider()
                Chosen(
                    stringResource(R.string.filter_language),
                    ShelfFilterTags.LANGUAGE_CHOOSE,
                    languages,
                    { it in draft.languages },
                ) { code ->
                    Tick(languageName(code), code in draft.languages, FilterTags.language(code)) {
                        draft = draft.copy(languages = draft.languages.toggled(code))
                    }
                }
            }
            if (options.libraries.size > 1 || draft.libraries.isNotEmpty()) {
                Divider()
                Chosen(
                    stringResource(R.string.filter_location),
                    ShelfFilterTags.LOCATION_CHOOSE,
                    options.libraries,
                    { it.id in draft.libraries },
                ) { library ->
                    Tick(library.name, library.id in draft.libraries, FilterTags.library(library.id)) {
                        draft = draft.copy(libraries = draft.libraries.toggled(library.id))
                    }
                }
            }
            val review = options.mayIdentify || draft.needsReview
            if (canHide || review) {
                Divider()
                Chips {
                    if (canHide) {
                        Tick(stringResource(R.string.filter_show_hidden), draft.showHidden, FilterTags.SHOW_HIDDEN) {
                            draft = draft.copy(showHidden = !draft.showHidden)
                        }
                    }
                    if (review) {
                        Tick(stringResource(R.string.detail_needs_review), draft.needsReview, FilterTags.NEEDS_REVIEW) {
                            draft = draft.copy(needsReview = !draft.needsReview)
                        }
                    }
                }
            }
            // A saved filter that is in force and says more than the ticks can.
            draft.rule?.let { rule ->
                Divider()
                Tick(rule.name, true, ShelfFilterTags.saved(rule.id)) { draft = draft.copy(rule = null) }
            }
        }
        FlowRow(
            Modifier.fillMaxWidth().padding(16.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End),
        ) {
            SheetMenu(
                // The account's default has no place for the rules of a saved filter, nor for a shelf the server does not
                // know yet: without it the default would show more than was asked for.
                canDefault = (options.canSaveDefault || onApply == null) && draft.rule == null && !draft.localOnly,
                canSave = onApply != null && draft.asksServer && draft.rule == null && !draft.localOnly,
                offline = offline,
                onDefault = { onMakeDefault(draft.copy(savedFrom = false)) },
                onSave = { saving = true },
            )
            TextButton(onClick = { draft = LibraryFilter.NONE }, modifier = Modifier.testTag(FilterTags.CLEAR)) {
                Text(stringResource(R.string.filter_clear))
            }
            if (onApply != null) {
                // Changed by hand, it is no longer the saved filter.
                val chosen = if (draft == filter) draft else draft.copy(savedFrom = false, shelfGone = false)
                Button(onClick = { onApply(chosen) }, modifier = Modifier.testTag(FilterTags.APPLY)) {
                    Text(stringResource(R.string.filter_apply))
                }
            }
        }
    }

    if (saving) {
        NameDialog(
            title = stringResource(R.string.saved_filter_save),
            initial = "",
            tag = ShelfFilterTags.SAVE_NAME,
            onDismiss = { saving = false },
        ) { name, _ ->
            actions.onSave(name, draft)
            saving = false
        }
    }
    when (editing) {
        null -> Unit
        Editing.Shelves -> EditShelves(options.shelves, actions) { editing = null }
        Editing.Saved -> EditSaved(options.saved, actions) { editing = null }
    }
}

/** ⋮: "Make default" and "Save this filter", where each can be. */
@Composable
private fun SheetMenu(
    canDefault: Boolean,
    canSave: Boolean,
    /** Saved filters are made by the server. */
    offline: Boolean,
    onDefault: () -> Unit,
    onSave: () -> Unit,
) {
    if (!canDefault && !canSave) return
    var open by remember { mutableStateOf(false) }
    Box {
        IconButton(onClick = { open = true }, modifier = Modifier.testTag(ShelfFilterTags.MENU)) {
            Icon(Icons.Filled.MoreVert, contentDescription = stringResource(R.string.sel_more))
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            if (canDefault) {
                DropdownMenuItem(
                    text = { Text(stringResource(R.string.filter_make_default)) },
                    onClick = {
                        open = false
                        onDefault()
                    },
                    modifier = Modifier.testTag(FilterTags.DEFAULT),
                )
            }
            if (canSave) {
                DropdownMenuItem(
                    text = {
                        Column {
                            Text(stringResource(R.string.saved_filter_save))
                            if (offline) Text(stringResource(R.string.needs_server), style = MaterialTheme.typography.labelSmall)
                        }
                    },
                    enabled = !offline,
                    onClick = {
                        open = false
                        onSave()
                    },
                    modifier = Modifier.testTag(ShelfFilterTags.SAVE),
                )
            }
        }
    }
}

@Composable
private fun EditShelves(
    shelves: List<ShelfChoice>,
    actions: ShelfSheetActions,
    onDone: () -> Unit,
) {
    var renaming by rememberSaveable { mutableStateOf<Long?>(null) }
    var deleting by rememberSaveable { mutableStateOf<Long?>(null) }
    EditList(
        stringResource(R.string.shelf_edit),
        shelves.map { it.id to it.name },
        onRename = { renaming = it },
        onDelete = { deleting = it },
        onDone = onDone,
    )
    shelves.firstOrNull { it.id == renaming }?.let { shelf ->
        NameDialog(
            title = stringResource(R.string.shelf_rename),
            initial = shelf.name,
            tag = ShelfFilterTags.RENAME_NAME,
            ordered = shelf.ordered,
            onDismiss = { renaming = null },
        ) { name, ordered ->
            // Left as it is, a folder inside another stays where it is.
            if (name.trim() != shelf.name) actions.onRenameShelf(shelf.id, name)
            if (ordered != shelf.ordered) actions.onShelfOrdered(shelf.id, ordered)
            renaming = null
        }
    }
    shelves.firstOrNull { it.id == deleting }?.let { shelf ->
        val books = stringResource(R.string.shelf_delete_question, shelf.name)
        val inner = shelves.filter { it.parentId == shelf.id }.joinToString(", ") { it.name }
        val question = if (inner.isEmpty()) books else "$books ${stringResource(R.string.shelf_delete_inner_stay, inner)}"
        Confirm(stringResource(R.string.shelf_delete_title, shelf.name), question, { deleting = null }) {
            actions.onDeleteShelf(shelf.id)
            deleting = null
        }
    }
}

@Composable
private fun EditSaved(
    saved: List<SavedFilter>,
    actions: ShelfSheetActions,
    onDone: () -> Unit,
) {
    var renaming by rememberSaveable { mutableStateOf<Long?>(null) }
    var deleting by rememberSaveable { mutableStateOf<Long?>(null) }
    EditList(
        stringResource(R.string.saved_filter_edit),
        saved.map { it.id to it.name },
        onRename = { renaming = it },
        onDelete = { deleting = it },
        onDone = onDone,
    )
    saved.firstOrNull { it.id == renaming }?.let { one ->
        NameDialog(
            title = stringResource(R.string.saved_filter_rename),
            initial = one.name,
            tag = ShelfFilterTags.RENAME_NAME,
            onDismiss = { renaming = null },
        ) { name, _ ->
            actions.onRenameSaved(one.id, name)
            renaming = null
        }
    }
    saved.firstOrNull { it.id == deleting }?.let { one ->
        Confirm(
            stringResource(R.string.shelf_delete_title, one.name),
            stringResource(R.string.saved_filter_delete_question, one.name),
            { deleting = null },
        ) {
            actions.onDeleteSaved(one.id)
            deleting = null
        }
    }
}

@Composable
private fun EditList(
    title: String,
    rows: List<Pair<Long, String>>,
    onRename: (Long) -> Unit,
    onDelete: (Long) -> Unit,
    onDone: () -> Unit,
) {
    AlertDialog(
        onDismissRequest = onDone,
        title = { Text(title) },
        text = {
            LazyColumn(Modifier.heightIn(max = 400.dp)) {
                items(rows, key = { it.first }) { (id, name) ->
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(name, Modifier.weight(1f))
                        IconButton(onClick = { onRename(id) }, modifier = Modifier.testTag(ShelfFilterTags.rename(id))) {
                            Icon(Icons.Filled.Edit, contentDescription = stringResource(R.string.folder_rename))
                        }
                        IconButton(onClick = { onDelete(id) }, modifier = Modifier.testTag(ShelfFilterTags.delete(id))) {
                            Icon(Icons.Filled.Delete, contentDescription = stringResource(R.string.folder_delete))
                        }
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = onDone) { Text(stringResource(R.string.ok)) } },
    )
}

@Composable
private fun NameDialog(
    title: String,
    initial: String,
    tag: String,
    onDismiss: () -> Unit,
    /** Not null: a shelf, which may keep an order. */
    ordered: Boolean? = null,
    onConfirm: (String, Boolean) -> Unit,
) {
    var name by rememberSaveable { mutableStateOf(initial) }
    var keeps by rememberSaveable { mutableStateOf(ordered == true) }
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
                    modifier = Modifier.testTag(tag),
                )
                if (ordered != null) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(stringResource(R.string.shelf_keeps_order), Modifier.weight(1f))
                        Switch(checked = keeps, onCheckedChange = { keeps = it }, modifier = Modifier.testTag(ShelfFilterTags.ORDERED))
                    }
                }
            }
        },
        confirmButton = {
            TextButton(
                onClick = { onConfirm(name, keeps) },
                enabled = name.isNotBlank(),
                modifier = Modifier.testTag(ShelfFilterTags.DIALOG_OK),
            ) {
                Text(stringResource(R.string.ok))
            }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.cancel)) } },
    )
}

@Composable
private fun Confirm(
    title: String,
    body: String,
    onDismiss: () -> Unit,
    onConfirm: () -> Unit,
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(title) },
        text = { Text(body) },
        confirmButton = {
            TextButton(onClick = onConfirm, modifier = Modifier.testTag(ShelfFilterTags.DIALOG_OK)) {
                Text(stringResource(R.string.folder_delete))
            }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.cancel)) } },
    )
}

@Composable
private fun Header(
    title: String,
    actions: @Composable () -> Unit = {},
) {
    Row(Modifier.fillMaxWidth().heightIn(min = 40.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(title, style = MaterialTheme.typography.titleSmall, modifier = Modifier.weight(1f))
        actions()
    }
}

@Composable
private fun Fold(
    label: String,
    open: Boolean,
    tag: String,
    onClick: () -> Unit,
) {
    TextButton(onClick = onClick, modifier = Modifier.testTag(tag)) {
        Text(label)
        Icon(if (open) Icons.Filled.KeyboardArrowUp else Icons.Filled.KeyboardArrowDown, contentDescription = null)
    }
}

@Composable
private fun EditButton(
    label: String,
    tag: String,
    onClick: () -> Unit,
) {
    IconButton(onClick = onClick, modifier = Modifier.testTag(tag)) {
        Icon(Icons.Filled.Edit, contentDescription = label, tint = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

/** A group that starts closed: what is ticked shows, the rest after "Choose". */
@Composable
private fun <T> Chosen(
    title: String,
    tag: String,
    all: List<T>,
    ticked: (T) -> Boolean,
    chip: @Composable (T) -> Unit,
) {
    var open by rememberSaveable { mutableStateOf(false) }
    Header(title) {
        Fold(stringResource(if (open) R.string.filter_less else R.string.filter_choose), open, tag) { open = !open }
    }
    val shown = if (open) all else all.filter(ticked)
    if (shown.isNotEmpty()) Chips { shown.forEach { chip(it) } }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Chips(content: @Composable () -> Unit) {
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) { content() }
}

@Composable
private fun Divider() {
    HorizontalDivider(Modifier.padding(vertical = 4.dp), color = MaterialTheme.colorScheme.outlineVariant)
}

@Composable
private fun Tick(
    label: String,
    selected: Boolean,
    tag: String,
    onClick: () -> Unit,
) {
    FilterChip(selected = selected, onClick = onClick, label = { Text(label) }, modifier = Modifier.testTag(tag))
}
