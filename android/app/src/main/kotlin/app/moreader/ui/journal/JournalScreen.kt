package app.moreader.ui.journal

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.InputChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.data.journal.JournalFilter
import app.moreader.data.journal.filtered
import app.moreader.data.journal.finishedBooks
import app.moreader.data.journal.ofBook
import app.moreader.data.journal.target
import app.moreader.data.model.ReadStatus
import app.moreader.data.repo.SimilarBook
import app.moreader.ui.clippings.ClippingPicture
import app.moreader.ui.common.CenteredProgress
import app.moreader.ui.common.MessageState
import app.moreader.ui.similar.SimilarRow
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import java.time.format.TextStyle

/** A border that says "this is the one you asked for". */
internal fun Modifier.highlight(on: Boolean): Modifier =
    if (!on) {
        this
    } else {
        composed {
            border(BorderStroke(2.dp, MaterialTheme.colorScheme.primary), RoundedCornerShape(12.dp))
                .semantics { selected = true }
        }
    }

private const val HIGHLIGHT_MS = 2_500L

/**
 * The Journal (ADR 0023): the search, then one list of books. [target] is where a link leads: the list scrolls there,
 * the entry is opened up and marked for a moment (and its editor opened).
 */
@Composable
fun JournalScreen(
    state: JournalState,
    actions: JournalActions,
    modifier: Modifier = Modifier,
    target: JournalTarget? = null,
    loadImage: ClippingImageLoader = { _, _, _ -> ClippingPicture.Unavailable },
    /** Set when the journal was opened from another screen. */
    onBack: (() -> Unit)? = null,
    /** The book of an editor for a book that is not in the journal yet. */
    unlistedBook: app.moreader.data.journal.JournalBook? = null,
    /** "For you" (ADR 0027), under "Reading now"; empty: no row. */
    forYou: List<SimilarBook> = emptyList(),
    onOpenForYou: (workId: Long) -> Unit = {},
) {
    // Followed once, not again after a rotation.
    var followed by rememberSaveable { mutableStateOf(false) }
    Column(modifier.fillMaxSize()) {
        Header(state, actions, onBack)
        if (state.data == null) {
            CenteredProgress()
        } else {
            Timeline(state, actions, target.takeUnless { followed }, loadImage, unlistedBook, forYou, onOpenForYou) { followed = true }
        }
    }
    NoteDialog(state, actions)
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun Header(
    state: JournalState,
    actions: JournalActions,
    onBack: (() -> Unit)?,
) {
    val ui = state.ui
    val query = ui.filter.query
    val search: (String) -> Unit = { actions.onFilter(ui.filter.copy(query = it)) }
    Column(Modifier.padding(horizontal = 16.dp, vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            if (onBack != null) {
                IconButton(onClick = onBack) {
                    Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = stringResource(R.string.back))
                }
            }
            OutlinedTextField(
                value = query,
                onValueChange = search,
                placeholder = { Text(stringResource(R.string.journal_search)) },
                leadingIcon = { Icon(Icons.Filled.Search, contentDescription = null) },
                trailingIcon = {
                    if (query.isNotEmpty()) {
                        IconButton(onClick = { search("") }) {
                            Icon(Icons.Filled.Close, contentDescription = stringResource(R.string.library_search_clear))
                        }
                    }
                },
                singleLine = true,
                shape = RoundedCornerShape(28.dp),
                modifier = Modifier.weight(1f).testTag(JournalTags.SEARCH),
            )
            FilterMenu(state, actions)
            OverflowMenu(actions)
        }
        ActiveFilters(state, actions)
    }
}

/** What is narrowing the list, each with its way out. */
@Composable
private fun ActiveFilters(
    state: JournalState,
    actions: JournalActions,
) {
    val ui = state.ui
    val chips = mutableListOf<Pair<String, () -> Unit>>()
    val f = ui.filter
    f.year?.let { chips += it.toString() to { actions.onFilter(f.copy(year = null)) } }
    f.status?.let { chips += statusName(it) to { actions.onFilter(f.copy(status = null)) } }
    if (f.withReview) chips += stringResource(R.string.journal_with_review) to { actions.onFilter(f.copy(withReview = false)) }
    if (chips.isEmpty()) return
    LazyRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        items(chips) { (label, remove) ->
            InputChip(
                selected = true,
                onClick = remove,
                label = { Text(label, maxLines = 1) },
                trailingIcon = { Icon(Icons.Filled.Close, contentDescription = stringResource(R.string.library_search_clear)) },
            )
        }
    }
}

@Composable
private fun statusName(status: ReadStatus): String =
    stringResource(if (status == ReadStatus.Abandoned) R.string.status_abandoned else R.string.status_finished)

@Composable
private fun FilterMenu(
    state: JournalState,
    actions: JournalActions,
) {
    var open by remember { mutableStateOf(false) }
    Box {
        IconButton(onClick = { open = true }, modifier = Modifier.testTag(JournalTags.FILTER)) {
            Icon(JournalIcons.Filter, contentDescription = stringResource(R.string.journal_filter))
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            fun choose(change: () -> Unit) {
                open = false
                change()
            }
            val f = state.ui.filter
            Item(stringResource(R.string.journal_year_all), f.year == null) { choose { actions.onFilter(f.copy(year = null)) } }
            state.data?.journal?.years.orEmpty().forEach { year ->
                Item(year.toString(), f.year == year) { choose { actions.onFilter(f.copy(year = year)) } }
            }
            HorizontalDivider()
            Item(stringResource(R.string.journal_status_all), f.status == null) { choose { actions.onFilter(f.copy(status = null)) } }
            listOf(ReadStatus.Finished, ReadStatus.Abandoned).forEach { status ->
                Item(statusName(status), f.status == status) { choose { actions.onFilter(f.copy(status = status)) } }
            }
            HorizontalDivider()
            Item(stringResource(R.string.journal_with_review), f.withReview) {
                choose { actions.onFilter(f.copy(withReview = !f.withReview)) }
            }
        }
    }
}

@Composable
private fun Item(
    label: String,
    selected: Boolean,
    onClick: () -> Unit,
) {
    DropdownMenuItem(
        text = { Text(label, maxLines = 1) },
        trailingIcon = if (selected) ({ Text("✓") }) else null,
        onClick = onClick,
    )
}

@Composable
private fun OverflowMenu(actions: JournalActions) {
    var open by remember { mutableStateOf(false) }
    Box {
        IconButton(onClick = { open = true }, modifier = Modifier.testTag(JournalTags.MENU)) {
            Icon(Icons.Filled.MoreVert, contentDescription = stringResource(R.string.journal_menu))
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            actions.onWords?.let { words ->
                DropdownMenuItem(
                    text = { Text(stringResource(R.string.words_title)) },
                    onClick = {
                        open = false
                        words()
                    },
                    modifier = Modifier.testTag(JournalTags.WORDS),
                )
            }
            DropdownMenuItem(
                text = { Text(stringResource(R.string.journal_export)) },
                onClick = {
                    open = false
                    actions.onExport()
                },
                modifier = Modifier.testTag(JournalTags.EXPORT),
            )
            DropdownMenuItem(
                text = { Text(stringResource(R.string.import_menu)) },
                onClick = {
                    open = false
                    actions.onImport()
                },
                modifier = Modifier.testTag(JournalTags.IMPORT),
            )
        }
    }
}

@Composable
private fun Timeline(
    state: JournalState,
    actions: JournalActions,
    target: JournalTarget?,
    loadImage: ClippingImageLoader,
    unlistedBook: app.moreader.data.journal.JournalBook?,
    forYou: List<SimilarBook>,
    onOpenForYou: (workId: Long) -> Unit,
    onFollowed: () -> Unit,
) {
    val data = state.data ?: return
    val ui = state.ui
    // Not again for every letter typed into a review.
    val rows = remember(data.journal, ui.filter) { journalRows(data.journal.filtered(ui.filter)) }
    val list = rememberLazyListState()
    // "For you" goes after "Reading now", before the months; not among search or filter results.
    val suggestions = forYou.takeUnless { ui.filter.active }.orEmpty()
    val split = rows.indexOfFirst { it is JournalRow.MonthHeader || it == JournalRow.Nothing }.takeIf { it >= 0 } ?: rows.size
    var highlighted by remember { mutableStateOf<String?>(null) }
    // The editor of a book with no entry on screen (never read, or filtered out) sits above everything.
    val pinned = ui.editing?.takeIf { rowIndexOf(rows, it.key) < 0 }

    fun editorFor(workId: Long): EditorState? {
        if (!ui.draftReady) return null
        val all = data.journal.timeline + data.journal.readingNow + data.journal.withoutRead
        val stored = all.firstOrNull { it.workId == workId && it.review != null }?.review
        return EditorState(ui.draft, stored?.ratingHalfStars, stored?.body.orEmpty(), stored != null, ui.saveFailed)
    }

    val scope = rememberCoroutineScope()
    LaunchedEffect(target, data.journal) {
        if (target == null) return@LaunchedEffect
        val entry = data.journal.target(target.readId, target.workId)
        val workId = target.workId
        if (entry != null) {
            actions.onExpand(entry.key)
            if (target.edit) actions.onEdit(Editing(entry.key, entry.workId, needsDate = entry.read == null))
            val index = rowIndexOf(journalRows(data.journal), entry.key)
            onFollowed()
            scope.launch {
                val extra = if (suggestions.isNotEmpty() && index >= split) 1 else 0
                if (index >= 0) list.scrollToItem(index + extra)
                highlighted = entry.key
                delay(HIGHLIGHT_MS)
                highlighted = null
            }
        } else if (workId != null && target.edit) {
            actions.onEdit(Editing("work-$workId", workId, needsDate = true))
            onFollowed()
        }
    }

    LazyColumn(
        state = list,
        contentPadding = PaddingValues(start = 16.dp, end = 16.dp, bottom = 24.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
        modifier = Modifier.fillMaxSize().testTag(JournalTags.LIST),
    ) {
        if (pinned != null) {
            val editor = editorFor(pinned.workId)
            if (editor != null) {
                item(key = "pinned") {
                    PinnedEditor(data.books[pinned.workId] ?: unlistedBook, editor, pinned.needsDate, actions, pinned.workId)
                }
            }
        }
        val row: @Composable (JournalRow) -> Unit = { row ->
            when (row) {
                JournalRow.Stats -> {
                    StatsStrip(
                        state.year,
                        state.summary,
                        state.stats,
                        ui.statsExpanded,
                        actions,
                        finished = data.journal.finishedBooks(state.year),
                        activity = state.activity?.takeIf { it.year == state.year.toLong() },
                    )
                }

                JournalRow.ReadingNowHeader -> {
                    SectionTitle(stringResource(R.string.journal_reading_now))
                }

                is JournalRow.MonthHeader -> {
                    val month = row.month
                    SectionTitle(
                        if (month == null) {
                            stringResource(R.string.journal_earlier)
                        } else {
                            month.month.getDisplayName(TextStyle.FULL_STANDALONE, LocalConfiguration.current.locales[0]) +
                                " " + month.year
                        },
                    )
                }

                is JournalRow.Entry -> {
                    val entry = row.entry
                    EntryCard(
                        entry = entry,
                        expanded = entry.key in ui.expanded,
                        editing = ui.editing?.key == entry.key,
                        clippings = if (entry.clippings > 0) data.clippings.ofBook(entry.workId) else emptyList(),
                        highlighted = highlighted == entry.key,
                        load = loadImage,
                        actions = actions,
                        readingNow = row.readingNow,
                        editor = if (ui.editing?.key == entry.key) editorFor(entry.workId) else null,
                        query = ui.filter.query,
                    )
                }

                JournalRow.Nothing -> {
                    if (ui.filter.active) {
                        MessageState(stringResource(R.string.journal_no_match), null)
                    } else {
                        MessageState(stringResource(R.string.journal_empty_title), stringResource(R.string.journal_empty_body))
                    }
                }
            }
        }
        items(rows.take(split), key = { it.key }) { row(it) }
        if (suggestions.isNotEmpty()) {
            item(key = "for-you") { SimilarRow(stringResource(R.string.for_you), suggestions, onOpenForYou) }
        }
        items(rows.drop(split), key = { it.key }) { row(it) }
    }
}

@Composable
private fun SectionTitle(text: String) {
    Text(text, style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(top = 6.dp))
}

/** The note being written for a clipping. Going away keeps the text; "Cancel" asks before it drops it. */
@Composable
internal fun NoteDialog(
    state: JournalState,
    actions: JournalActions,
) {
    val id = state.ui.noteFor ?: return
    if (!state.ui.noteReady) return
    val stored = state.data
        ?.clippings
        ?.firstOrNull { it.id == id }
        ?.note
        .orEmpty()
    val text = state.ui.noteDraft ?: stored
    var asking by rememberSaveable(id) { mutableStateOf(false) }
    AlertDialog(
        onDismissRequest = actions.onCloseNote,
        title = { Text(stringResource(R.string.clipping_edit_note)) },
        text = {
            OutlinedTextField(
                value = text,
                onValueChange = actions.onTypeNote,
                label = { Text(stringResource(R.string.clipping_note)) },
                maxLines = 5,
                modifier = Modifier.testTag(JournalTags.NOTE),
            )
        },
        confirmButton = {
            TextButton(onClick = { actions.onNote(id, text) }, modifier = Modifier.testTag(JournalTags.NOTE_SAVE)) {
                Text(stringResource(R.string.player_save))
            }
        },
        dismissButton = {
            TextButton(onClick = { if (text != stored) asking = true else actions.onDiscardNote() }) {
                Text(stringResource(R.string.cancel))
            }
        },
    )
    if (asking) {
        DiscardDialog(
            onDiscard = {
                asking = false
                actions.onDiscardNote()
            },
            onKeep = { asking = false },
        )
    }
}
