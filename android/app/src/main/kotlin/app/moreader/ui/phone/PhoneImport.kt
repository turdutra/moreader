package app.moreader.ui.phone

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Checkbox
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.toggleableState
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.moreader.R
import app.moreader.data.db.PhoneBookEntity
import app.moreader.data.phone.ImportProblem
import app.moreader.data.phone.ImportState
import app.moreader.data.phone.PhoneIds
import app.moreader.data.phone.PhoneImporter
import app.moreader.data.phone.contentSources

object PhoneTags {
    const val MENU = "phone-menu"
    const val ADD = "phone-add"
    const val CHECK = "phone-check"
    const val PROGRESS = "phone-import-progress"
    const val CANCEL = "phone-import-cancel"
    const val RESULT = "phone-import-result"
    const val OPEN = "phone-import-open"
}

/**
 * The top bar menu of the books from the phone: "Add books from this phone" (the system's file picker, several files at
 * once) and whether new ones are looked up on the server.
 */
@Composable
fun AddBooksMenu(
    importer: PhoneImporter,
    checkServer: Boolean,
    onCheckServer: (Boolean) -> Unit,
) {
    val resolver = LocalContext.current.applicationContext.contentResolver
    var open by remember { mutableStateOf(false) }
    val picker =
        rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris ->
            if (uris.isNotEmpty()) importer.start { contentSources(resolver, uris) }
        }
    Box {
        IconButton(onClick = { open = true }, modifier = Modifier.testTag(PhoneTags.MENU)) {
            Icon(Icons.Filled.MoreVert, contentDescription = stringResource(R.string.phone_menu))
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            DropdownMenuItem(
                text = { Text(stringResource(R.string.phone_add)) },
                modifier = Modifier.testTag(PhoneTags.ADD),
                onClick = {
                    open = false
                    // Many book formats have no registered type: every file can be picked, the app says what it cannot open.
                    picker.launch(arrayOf("*/*"))
                },
            )
            DropdownMenuItem(
                text = {
                    Column(Modifier.padding(vertical = 8.dp)) {
                        Text(stringResource(R.string.phone_check_setting))
                        Text(stringResource(R.string.phone_check_setting_hint), style = MaterialTheme.typography.bodySmall)
                    }
                },
                trailingIcon = { Checkbox(checked = checkServer, onCheckedChange = null) },
                modifier = Modifier.testTag(PhoneTags.CHECK).semantics { toggleableState = ToggleableState(checkServer) },
                onClick = { onCheckServer(!checkServer) },
            )
        }
    }
}

/**
 * The copy that runs (with Cancel) and what came of it, over whatever is on screen: an import may be started from
 * another app.
 *
 * @param onOpen opens the one book that was added; null while nobody is signed in (there is nothing to open it from)
 */
@Composable
fun PhoneImportHost(
    importer: PhoneImporter,
    onOpen: ((itemId: Long, kind: String, title: String) -> Unit)?,
) {
    val state by importer.state.collectAsStateWithLifecycle()
    when (val current = state) {
        null -> Unit
        is ImportState.Running -> ImportProgressDialog(current, importer::cancel)
        is ImportState.Done -> ImportResultDialog(current, onOpen, importer::dismiss)
    }
}

@Composable
private fun ImportProgressDialog(
    state: ImportState.Running,
    onCancel: () -> Unit,
) {
    val progress = state.progress
    AlertDialog(
        // Only Cancel stops it: a tap outside must not.
        onDismissRequest = {},
        title = { Text(stringResource(R.string.phone_importing)) },
        text = {
            Column(Modifier.testTag(PhoneTags.PROGRESS), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                if (progress != null && progress.total > 0) {
                    LinearProgressIndicator(
                        progress = { (progress.bytes.toFloat() / progress.total).coerceIn(0f, 1f) },
                        modifier = Modifier.fillMaxWidth(),
                    )
                } else {
                    LinearProgressIndicator(Modifier.fillMaxWidth())
                }
                if (progress != null) {
                    Text(stringResource(R.string.phone_importing_file, progress.index, progress.count, progress.name))
                }
            }
        },
        confirmButton = {},
        dismissButton = {
            TextButton(onClick = onCancel, modifier = Modifier.testTag(PhoneTags.CANCEL)) { Text(stringResource(R.string.cancel)) }
        },
    )
}

@Composable
private fun problemText(problem: ImportProblem): String =
    stringResource(
        when (problem) {
            ImportProblem.Unsupported -> R.string.phone_problem_unsupported
            ImportProblem.Unreadable -> R.string.phone_problem_unreadable
            ImportProblem.Protected -> R.string.phone_problem_protected
            ImportProblem.OverLimit -> R.string.phone_problem_over_limit
            ImportProblem.NoSpace -> R.string.phone_problem_no_space
        },
    )

@Composable
private fun ImportResultDialog(
    state: ImportState.Done,
    onOpen: ((itemId: Long, kind: String, title: String) -> Unit)?,
    onDismiss: () -> Unit,
) {
    val summary = state.summary
    val only: PhoneBookEntity? = summary.added.singleOrNull()
    AlertDialog(
        onDismissRequest = onDismiss,
        title = {
            val count = summary.added.size
            Text(
                if (count == 0) {
                    stringResource(R.string.phone_added_none)
                } else {
                    pluralStringResource(R.plurals.phone_added, count, count)
                },
            )
        },
        text = {
            Column(
                Modifier.verticalScroll(rememberScrollState()).testTag(PhoneTags.RESULT),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                summary.added.forEach { book ->
                    val linked = state.linked[PhoneIds.itemId(book.id)]
                    Text(if (linked != null) stringResource(R.string.phone_linked, linked.title) else book.title)
                }
                if (summary.duplicates > 0) {
                    Text(pluralStringResource(R.plurals.phone_duplicates, summary.duplicates, summary.duplicates))
                }
                summary.failures.forEach { failure ->
                    Text(
                        if (failure.name.isEmpty()) {
                            problemText(failure.problem)
                        } else {
                            stringResource(R.string.phone_problem_file, failure.name, problemText(failure.problem))
                        },
                    )
                }
                if (summary.added.isNotEmpty() && onOpen == null) Text(stringResource(R.string.phone_sign_in_to_read))
            }
        },
        confirmButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.ok)) } },
        dismissButton =
            if (only != null && onOpen != null) {
                {
                    TextButton(
                        onClick = {
                            val id = PhoneIds.itemId(only.id)
                            onDismiss()
                            onOpen(state.linked[id]?.itemId ?: id, only.kind, only.title)
                        },
                        modifier = Modifier.testTag(PhoneTags.OPEN),
                    ) { Text(stringResource(R.string.phone_open)) }
                }
            } else {
                null
            },
    )
}
