package app.moreader.ui.detail

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Checkbox
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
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
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.data.model.ItemKind
import app.moreader.data.model.ReadFormat
import app.moreader.data.model.ReadStatus
import app.moreader.data.model.WorkDetail
import app.moreader.data.model.WorkItem
import app.moreader.data.sync.Mark
import app.moreader.data.sync.MyRead
import app.moreader.data.sync.ReadDraft
import app.moreader.ui.common.formatBytes
import app.moreader.ui.common.formatClock
import app.moreader.ui.common.formatDuration
import app.moreader.ui.common.label
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.doubleOrNull
import kotlinx.serialization.json.intOrNull

private const val MAX_REVIEW = 20_000

/**
 * My review. [prompt]: the book was just rated and a review is only offered ("Skip"); otherwise it was asked for.
 * [onDelete] removes the text (the rating stays).
 */
@Composable
internal fun ReviewDialog(
    body: String,
    prompt: Boolean,
    onSave: (String) -> Unit,
    onDelete: () -> Unit,
    onDismiss: () -> Unit,
) {
    var draft by rememberSaveable { mutableStateOf(body) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = {
            Text(stringResource(if (prompt) R.string.personal_review_prompt_title else R.string.personal_review_title))
        },
        text = {
            OutlinedTextField(
                value = draft,
                onValueChange = { draft = it.take(MAX_REVIEW) },
                placeholder = { Text(stringResource(R.string.personal_review_hint)) },
                minLines = 4,
                maxLines = 10,
                modifier = Modifier.fillMaxWidth().testTag(PersonalTags.REVIEW_TEXT),
            )
        },
        confirmButton = {
            TextButton(onClick = { onSave(draft) }, modifier = Modifier.testTag(PersonalTags.REVIEW_SAVE)) {
                Text(stringResource(R.string.player_save))
            }
        },
        dismissButton = {
            Row {
                if (!prompt && body.isNotBlank()) {
                    TextButton(onClick = onDelete, modifier = Modifier.testTag(PersonalTags.REVIEW_DELETE)) {
                        Text(stringResource(R.string.personal_review_delete))
                    }
                }
                TextButton(onClick = onDismiss, modifier = Modifier.testTag(PersonalTags.REVIEW_SKIP)) {
                    Text(stringResource(if (prompt) R.string.personal_review_skip else R.string.cancel))
                }
            }
        },
    )
}

/** "Write a review?" after rating; the button leads to the editor in the Journal. */
@Composable
internal fun ReviewPrompt(
    onWrite: () -> Unit,
    onSkip: () -> Unit,
) {
    AlertDialog(
        onDismissRequest = onSkip,
        title = { Text(stringResource(R.string.personal_review_prompt_title)) },
        confirmButton = {
            TextButton(onClick = onWrite, modifier = Modifier.testTag(PersonalTags.REVIEW_WRITE)) {
                Text(stringResource(R.string.journal_write_review))
            }
        },
        dismissButton = {
            TextButton(onClick = onSkip, modifier = Modifier.testTag(PersonalTags.REVIEW_SKIP)) {
                Text(stringResource(R.string.personal_review_skip))
            }
        },
    )
}

@Composable
internal fun FoldersDialog(
    personal: WorkPersonal,
    onToggle: (folderId: Long, add: Boolean) -> Unit,
    onDismiss: () -> Unit,
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.personal_folders_title)) },
        text = {
            if (personal.folders.isEmpty()) {
                Text(stringResource(R.string.personal_no_folders))
            } else {
                LazyColumn {
                    items(personal.folders, key = { it.id }) { f ->
                        val inside = f.id in personal.inFolders
                        Row(
                            Modifier.fillMaxWidth().testTag(PersonalTags.folder(f.id)).clickable { onToggle(f.id, !inside) },
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Checkbox(checked = inside, onCheckedChange = { onToggle(f.id, it) })
                            Text(f.name)
                        }
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.ok)) } },
    )
}

private val STATUSES = listOf(ReadStatus.Want, ReadStatus.Reading, ReadStatus.Finished, ReadStatus.Abandoned)

/** The reading history: the reads, changing and removing them, and adding a past one. */
@Composable
internal fun HistoryDialog(
    reads: List<MyRead>,
    onSave: (id: Long?, draft: ReadDraft) -> Unit,
    onDelete: (id: Long) -> Unit,
    onDismiss: () -> Unit,
) {
    // null: the list; 0: a new read; otherwise the read being edited.
    var editing by remember { mutableStateOf<Long?>(null) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.history_title)) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                val id = editing
                if (id != null) {
                    ReadForm(
                        read = reads.firstOrNull { it.id == id },
                        reads = reads,
                        onSave = {
                            onSave(id.takeIf { id != NEW_READ }, it)
                            editing = null
                        },
                        onCancel = { editing = null },
                    )
                } else {
                    if (reads.isEmpty()) Text(stringResource(R.string.history_empty))
                    for (read in reads) {
                        Column {
                            Text(read.status.label(), style = MaterialTheme.typography.titleSmall)
                            val dates = listOfNotNull(read.startedOn, read.finishedOn).distinct().joinToString(" – ")
                            val format = formatName(read.formatHint)
                            listOfNotNull(dates.ifEmpty { null }, format)
                                .takeIf { it.isNotEmpty() }
                                ?.let { Text(it.joinToString(" · "), style = MaterialTheme.typography.bodySmall) }
                            Row {
                                TextButton(onClick = { editing = read.id }, modifier = Modifier.testTag(PersonalTags.readEdit(read.id))) {
                                    Text(stringResource(R.string.history_edit))
                                }
                                TextButton(onClick = { onDelete(read.id) }, modifier = Modifier.testTag(PersonalTags.readDelete(read.id))) {
                                    Text(stringResource(R.string.folder_delete))
                                }
                            }
                        }
                        HorizontalDivider()
                    }
                    TextButton(onClick = { editing = NEW_READ }, modifier = Modifier.testTag(HistoryTags.ADD)) {
                        Text(stringResource(R.string.history_add))
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.player_close_dialog)) } },
    )
}

private const val NEW_READ = 0L

object HistoryTags {
    const val ADD = "history-add"
    const val STARTED = "history-started"
    const val FINISHED = "history-finished"
    const val SAVE = "history-save"
}

@Composable
private fun formatName(wire: String?): String? =
    when (wire) {
        ReadFormat.Ebook.wire -> stringResource(R.string.history_ebook)
        ReadFormat.Audiobook.wire -> stringResource(R.string.kind_audio)
        else -> null
    }

/** One read being typed. Internal for the tests: a dialog that resizes around a text field hangs Robolectric. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun ReadForm(
    read: MyRead?,
    reads: List<MyRead>,
    onSave: (ReadDraft) -> Unit,
    onCancel: () -> Unit,
) {
    var status by remember { mutableStateOf(read?.status?.takeIf { it != ReadStatus.Unknown } ?: ReadStatus.Finished) }
    var started by remember { mutableStateOf(read?.startedOn.orEmpty()) }
    var finished by remember { mutableStateOf(read?.finishedOn.orEmpty()) }
    var format by remember { mutableStateOf(ReadFormat.entries.firstOrNull { it.wire == read?.formatHint }) }
    var problem by remember { mutableStateOf<Int?>(null) }
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        for (s in STATUSES) {
            FilterChip(
                selected = status == s,
                onClick = { status = s },
                label = { Text(s.label()) },
                modifier = Modifier.testTag("history-status-${s.wire}"),
            )
        }
    }
    if (hasStart(status)) DateField(started, { started = it }, R.string.history_started, HistoryTags.STARTED)
    if (hasFinish(status)) {
        DateField(
            finished,
            { finished = it },
            if (status == ReadStatus.Finished) R.string.history_finished else R.string.history_gave_up,
            HistoryTags.FINISHED,
        )
    }
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        for (option in listOf(null, ReadFormat.Ebook, ReadFormat.Audiobook)) {
            FilterChip(
                selected = format == option,
                onClick = { format = option },
                label = { Text(formatName(option?.wire) ?: stringResource(R.string.history_format_unsaid)) },
            )
        }
    }
    problem?.let { Text(stringResource(it), color = MaterialTheme.colorScheme.error) }
    Row {
        TextButton(
            onClick = {
                val draft = ReadDraft(status, started, finished, format).tidied()
                val open = status == ReadStatus.Want || status == ReadStatus.Reading
                val otherOpen =
                    reads.any { it.id != read?.id && (it.status == ReadStatus.Want || it.status == ReadStatus.Reading) }
                problem =
                    when (readProblem(draft)) {
                        ReadProblem.BadStart -> R.string.history_bad_start
                        ReadProblem.FinishMissing -> R.string.history_finish_missing
                        ReadProblem.BadFinish -> R.string.history_bad_finish
                        ReadProblem.FinishBeforeStart -> R.string.history_finish_before_start
                        null -> R.string.history_open_exists.takeIf { open && otherOpen }
                    }
                if (problem == null) onSave(draft)
            },
            modifier = Modifier.testTag(HistoryTags.SAVE),
        ) {
            Text(stringResource(R.string.player_save))
        }
        TextButton(onClick = onCancel) { Text(stringResource(R.string.cancel)) }
    }
}

@Composable
private fun DateField(
    value: String,
    onChange: (String) -> Unit,
    label: Int,
    tag: String,
) {
    OutlinedTextField(
        value = value,
        onValueChange = { onChange(it.take(10)) },
        label = { Text(stringResource(label)) },
        placeholder = { Text(stringResource(R.string.history_date_hint)) },
        singleLine = true,
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Text),
        modifier = Modifier.fillMaxWidth().testTag(tag),
    )
}

/** My highlights, notes and bookmarks in every format of the book, with the Markdown export. */
@Composable
internal fun NotesDialog(
    items: List<WorkItem>,
    marks: Map<Long, List<Mark>>,
    onDelete: (WorkItem, String) -> Unit,
    onExport: (itemId: Long) -> Unit,
    onDismiss: () -> Unit,
) {
    val marked = items.filter { !marks[it.id].isNullOrEmpty() }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.notes_title)) },
        text = {
            if (marked.isEmpty()) {
                Text(stringResource(R.string.notes_empty))
            } else {
                LazyColumn(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    for (item in marked) {
                        item(key = "format-${item.id}") {
                            Text(item.kind.label(), style = MaterialTheme.typography.titleSmall)
                        }
                        items(marks[item.id].orEmpty(), key = { it.id }) { mark -> MarkRow(mark) { onDelete(item, mark.id) } }
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.player_close_dialog)) } },
        dismissButton = {
            // Comic page bookmarks are not part of the server's export.
            marked.firstOrNull { it.kind != ItemKind.Comic }?.let { item ->
                TextButton(
                    onClick = {
                        onDismiss()
                        onExport(item.id)
                    },
                    modifier = Modifier.testTag("notes-export"),
                ) {
                    Text(stringResource(R.string.export_title))
                }
            }
        },
    )
}

private fun JsonObject.text(name: String) = (this[name] as? JsonPrimitive)?.contentOrNull

@Composable
private fun MarkRow(
    mark: Mark,
    onDelete: () -> Unit,
) {
    val locator = mark.locator
    val quote = (locator["text"] as? JsonObject)?.text("highlight")
    val page = (locator["page"] as? JsonPrimitive)?.intOrNull
    val total = (locator["locations"] as? JsonObject)?.get("totalProgression")?.let { (it as? JsonPrimitive)?.doubleOrNull }
    val place =
        mark.audioSeconds?.let { formatClock(it) }
            ?: page?.let { stringResource(R.string.notes_page, it) }
            ?: listOfNotNull(locator.text("title"), total?.let { "${(it * 100).toInt()}%" }).joinToString(" · ").ifEmpty { null }
    Column {
        Text(
            listOfNotNull(stringResource(if (mark.isHighlight) R.string.notes_highlight else R.string.notes_bookmark), place)
                .joinToString(" · "),
            style = MaterialTheme.typography.labelMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        quote?.takeIf { it.isNotBlank() }?.let { Text("“$it”", style = MaterialTheme.typography.bodyMedium) }
        mark.note?.let { Text(it, style = MaterialTheme.typography.bodyMedium) }
        TextButton(onClick = onDelete, modifier = Modifier.testTag(PersonalTags.markDelete(mark.id))) {
            Text(stringResource(R.string.folder_delete))
        }
    }
}

/** What the book is on disk: identifiers, and per format its length and files. Folder paths are for admins only. */
@Composable
internal fun FileDetailsDialog(
    work: WorkDetail,
    files: Map<Long, List<BookFile>>,
    admin: Boolean,
    onDismiss: () -> Unit,
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.detail_file_details_title)) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                work.publishedYear?.let { Text(stringResource(R.string.detail_published, it)) }
                work.isbn?.let { Text("ISBN $it") }
                work.asin?.let { Text("ASIN $it") }
                if (work.items.isEmpty()) Text(stringResource(R.string.detail_no_items))
                for (item in work.items) {
                    Column(Modifier.padding(top = 4.dp)) {
                        Text(item.kind.label(), style = MaterialTheme.typography.titleSmall)
                        val facts =
                            listOfNotNull(
                                item.durationSeconds?.let { formatDuration(it) },
                                item.pages?.let { pluralStringResource(R.plurals.detail_pages, it, it) },
                                pluralStringResource(R.plurals.detail_files, item.filesCount, item.filesCount),
                                if (item.missing) stringResource(R.string.work_missing) else null,
                            )
                        Text(facts.joinToString(" · "), style = MaterialTheme.typography.bodySmall)
                        val list = files[item.id]
                        if (list == null) {
                            Text(
                                stringResource(R.string.detail_files_unavailable),
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                        for (file in list.orEmpty()) {
                            val name = if (admin) file.path else file.path.substringAfterLast('/')
                            val extra =
                                listOfNotNull(
                                    formatBytes(file.size),
                                    file.durationSeconds?.let { formatClock(it) },
                                    if (file.missing) stringResource(R.string.work_missing) else null,
                                )
                            Text("$name (${extra.joinToString(", ")})", style = MaterialTheme.typography.bodySmall)
                        }
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.player_close_dialog)) } },
    )
}
