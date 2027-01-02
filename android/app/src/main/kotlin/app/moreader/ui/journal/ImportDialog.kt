package app.moreader.ui.journal

import android.content.ActivityNotFoundException
import android.content.Context
import android.net.Uri
import android.text.format.DateFormat
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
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
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.data.api.ImportCountsDto
import app.moreader.data.api.ImportInfoDto
import app.moreader.data.api.ImportLineDto
import app.moreader.data.api.ImportProblemDto
import app.moreader.data.api.ImportSourceDto
import app.moreader.data.api.ImportStateDto
import app.moreader.data.journal.ImportBusy
import app.moreader.data.journal.ImportError
import app.moreader.data.journal.ImportUi
import app.moreader.data.journal.MAX_IMPORT_BYTES
import app.moreader.ui.common.message
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.IOException
import java.util.Date

object ImportTags {
    const val DIALOG = "import-dialog"
    const val CHOOSE = "import-choose"
    const val START = "import-start"
    const val UNDO = "import-undo"
    const val BOOKS = "import-books"
}

/** How many lines of the file the folded list shows. */
private const val LINES_SHOWN = 200

/** The bytes of the file, at most one more than the server takes; null when it cannot be opened. */
private suspend fun bytesOf(
    context: Context,
    uri: Uri,
): ByteArray? =
    withContext(Dispatchers.IO) {
        try {
            context.contentResolver.openInputStream(uri)?.use { input ->
                val out = java.io.ByteArrayOutputStream()
                val buffer = ByteArray(64 * 1024)
                while (out.size() <= MAX_IMPORT_BYTES) {
                    val read = input.read(buffer, 0, minOf(buffer.size, MAX_IMPORT_BYTES + 1 - out.size()))
                    if (read < 0) break
                    out.write(buffer, 0, read)
                }
                out.toByteArray()
            }
        } catch (_: IOException) {
            null
        } catch (_: SecurityException) {
            null
        }
    }

/** Choose the file, see what was understood, import, and take it back: one dialog, the numbers first. */
@Composable
fun ImportDialog(
    viewModel: ImportViewModel,
    state: ImportUi,
    onDismiss: () -> Unit,
) {
    val context = LocalContext.current.applicationContext
    var cannotChoose by remember { mutableStateOf(false) }
    val pick =
        rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
            if (uri != null) viewModel.choose { bytesOf(context, uri) }
        }
    ImportContent(
        state = state,
        cannotChoose = cannotChoose,
        onChoose = {
            // File providers name CSV in many ways, so every file is offered and the server says what it is.
            try {
                pick.launch(arrayOf("*/*"))
            } catch (_: ActivityNotFoundException) {
                cannotChoose = true
            }
        },
        onOptions = viewModel::options,
        onStart = viewModel::start,
        onUndo = viewModel::undo,
        onDismiss = onDismiss,
    )
}

@Composable
internal fun ImportContent(
    state: ImportUi,
    cannotChoose: Boolean = false,
    onChoose: () -> Unit,
    onOptions: (app.moreader.data.journal.ImportOptions) -> Unit,
    onStart: () -> Unit,
    onUndo: (Long) -> Unit,
    onDismiss: () -> Unit,
) {
    val result = state.result
    val preview = state.preview
    AlertDialog(
        modifier = Modifier.testTag(ImportTags.DIALOG),
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.import_title)) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                if (result != null) {
                    Done(state, onUndo)
                } else {
                    Text(stringResource(R.string.import_intro))
                    OutlinedButton(
                        onClick = onChoose,
                        enabled = state.busy != ImportBusy.Importing,
                        modifier = Modifier.testTag(ImportTags.CHOOSE),
                    ) { Text(stringResource(R.string.import_choose)) }
                }
                if (state.busy == ImportBusy.Reading || state.busy == ImportBusy.Importing) {
                    Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
                        CircularProgressIndicator()
                        Text(
                            stringResource(
                                if (state.busy == ImportBusy.Reading) R.string.import_reading else R.string.import_running,
                            ),
                        )
                    }
                }
                if (result == null && preview != null) {
                    Numbers(preview.counts)
                    if (preview.counts.new > 0) Muted(stringResource(R.string.import_private))
                    val idle = state.busy == null
                    val options = state.options
                    Option(R.string.import_option_reviews, options.reviews, idle) { onOptions(options.copy(reviews = it)) }
                    Option(R.string.import_option_shelves, options.shelves, idle) { onOptions(options.copy(shelves = it)) }
                    Option(R.string.import_option_to_read, options.toRead, idle) { onOptions(options.copy(toRead = it)) }
                    if (preview.counts.shelvesLeftOut > 0) {
                        val n = preview.counts.shelvesLeftOut.toInt()
                        Muted(pluralStringResource(R.plurals.import_shelves_left_out, n, n))
                    }
                    Books(preview.lines)
                    if (added(preview.counts).isEmpty()) Text(stringResource(R.string.import_nothing_new))
                    added(preview.counts).forEach { Text(it) }
                }
                state.error?.let { Text(errorText(it), color = MaterialTheme.colorScheme.error) }
                if (cannotChoose) Text(stringResource(R.string.import_cannot_read_file), color = MaterialTheme.colorScheme.error)
                if (result == null) Earlier(state.earlier, state.busy == null, onUndo)
            }
        },
        confirmButton = {
            if (result == null && preview != null && added(preview.counts).isNotEmpty()) {
                TextButton(onClick = onStart, enabled = state.busy == null, modifier = Modifier.testTag(ImportTags.START)) {
                    Text(stringResource(R.string.import_start))
                }
            }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.import_close)) } },
    )
}

@Composable
private fun Done(
    state: ImportUi,
    onUndo: (Long) -> Unit,
) {
    val result = state.result ?: return
    val id = result.id
    if (state.undone) {
        Text(stringResource(R.string.import_undone))
    } else if (id == null) {
        Text(stringResource(R.string.import_nothing_new))
    } else {
        val books = result.counts.books.toInt()
        Text(pluralStringResource(R.plurals.import_done, books, books))
        added(result.counts).forEach { Text(it) }
        OutlinedButton(onClick = { onUndo(id) }, enabled = state.busy == null, modifier = Modifier.testTag(ImportTags.UNDO)) {
            Text(stringResource(R.string.import_undo))
        }
    }
}

/** The numbers above the button, leaving out what is zero. */
@Composable
private fun Numbers(counts: ImportCountsDto) {
    val lines = counts.lines.toInt()
    Text(pluralStringResource(R.plurals.import_lines_in_file, lines, lines), style = MaterialTheme.typography.titleMedium)
    listOf(
        counts.library to R.string.import_in_library,
        counts.new to R.string.import_not_in_library,
        counts.alreadyThere to R.string.import_already_there,
        counts.nothing to R.string.import_left_out,
        counts.ageLimit to R.string.import_age_limit,
        counts.unreadable to R.string.import_unreadable,
    ).filter { it.first > 0 }.forEach { (n, text) -> Text(stringResource(text, n.toString())) }
}

/** What would be, or was, written. */
@Composable
private fun added(counts: ImportCountsDto): List<String> =
    listOf(
        counts.reads to R.plurals.import_reads,
        counts.reviews to R.plurals.import_reviews,
        counts.shelved to R.plurals.import_shelved,
    ).filter { it.first > 0 }.map { (n, text) -> pluralStringResource(text, n.toInt(), n.toInt()) }

@Composable
private fun Option(
    label: Int,
    checked: Boolean,
    enabled: Boolean,
    onChange: (Boolean) -> Unit,
) {
    Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier = Modifier.fillMaxWidth().clickable(enabled = enabled) { onChange(!checked) },
    ) {
        Checkbox(checked = checked, onCheckedChange = onChange, enabled = enabled)
        Text(stringResource(label))
    }
}

@Composable
private fun Books(lines: List<ImportLineDto>) {
    var open by rememberSaveable { mutableStateOf(false) }
    TextButton(onClick = { open = !open }, modifier = Modifier.testTag(ImportTags.BOOKS)) {
        Text(stringResource(R.string.import_show_books))
    }
    if (!open) return
    LazyColumn(Modifier.heightIn(max = 240.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        items(lines.take(LINES_SHOWN)) { line ->
            Column {
                Text(line.title.ifEmpty { stringResource(R.string.import_line, line.line.toString()) })
                line.author?.let { Muted(it) }
                Muted(stateText(line))
            }
        }
        if (lines.size > LINES_SHOWN) {
            item { Muted(stringResource(R.string.import_showing_first, LINES_SHOWN.toString())) }
        }
    }
}

@Composable
private fun stateText(line: ImportLineDto): String {
    val state =
        stringResource(
            when (line.state) {
                ImportStateDto.Library -> R.string.import_state_library
                ImportStateDto.New -> R.string.import_state_new
                ImportStateDto.AlreadyThere -> R.string.import_state_already
                ImportStateDto.Nothing -> R.string.import_state_nothing
                ImportStateDto.AgeLimit -> R.string.import_state_age
                ImportStateDto.Unreadable -> R.string.import_state_unreadable
            },
        )
    val more =
        when (line.problem) {
            ImportProblemDto.NoTitle -> stringResource(R.string.import_problem_no_title)
            ImportProblemDto.NotText -> stringResource(R.string.import_problem_not_text)
            ImportProblemDto.Broken -> stringResource(R.string.import_problem_broken)
            null -> line.workTitle
        }
    return if (more == null) state else "$state: $more"
}

@Composable
private fun Earlier(
    imports: List<ImportInfoDto>,
    idle: Boolean,
    onUndo: (Long) -> Unit,
) {
    if (imports.isEmpty()) return
    val context = LocalContext.current
    Text(stringResource(R.string.import_earlier), style = MaterialTheme.typography.titleSmall)
    imports.forEach { item ->
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            val source = if (item.source == ImportSourceDto.Goodreads) "Goodreads" else "StoryGraph" // i18n-ignore
            val date = DateFormat.getMediumDateFormat(context).format(Date(item.createdAt * 1000))
            Text(stringResource(R.string.import_entry, source, date), modifier = Modifier.weight(1f))
            if (item.undoneAt != null) {
                Muted(stringResource(R.string.import_entry_undone))
            } else if (item.undoUntil != null) {
                TextButton(onClick = { onUndo(item.id) }, enabled = idle) { Text(stringResource(R.string.import_undo)) }
            }
        }
    }
}

@Composable
private fun Muted(text: String) {
    Text(text, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
}

@Composable
private fun errorText(error: ImportError): String =
    when (error) {
        ImportError.TooBig -> stringResource(R.string.import_too_big)
        ImportError.CannotRead -> stringResource(R.string.import_cannot_read_file)
        ImportError.NotSupported -> stringResource(R.string.import_not_supported)
        ImportError.Offline -> stringResource(R.string.import_offline)
        is ImportError.Server -> error.error.message()
    }
