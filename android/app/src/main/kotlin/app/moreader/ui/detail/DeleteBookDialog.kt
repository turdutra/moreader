package app.moreader.ui.detail

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.ui.common.formatBytes
import app.moreader.ui.common.label
import app.moreader.ui.common.message

class DeleteActions(
    val onAsk: () -> Unit,
    val onChoose: (index: Int) -> Unit,
    val onConfirm: () -> Unit,
    val onDismiss: () -> Unit,
)

/** What goes to the trash, with its files and their size, before it does (ADR 0030). */
@Composable
fun DeleteBookDialog(
    title: String,
    deletion: Deletion,
    actions: DeleteActions,
) {
    AlertDialog(
        onDismissRequest = actions.onDismiss,
        title = { Text(stringResource(R.string.delete_title, title)) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                if (deletion.choices.size > 1) Choices(deletion, actions.onChoose)
                Text(
                    stringResource(
                        if (deletion.choice.wholeBook) R.string.delete_body_book else R.string.delete_body_format,
                    ),
                )
                if (deletion.files == null) {
                    if (deletion.error == null) LinearProgressIndicator(Modifier.fillMaxWidth())
                } else {
                    val files = deletion.chosenFiles
                    for (file in files) {
                        Text("${file.path} · ${formatBytes(file.size)}", style = MaterialTheme.typography.bodySmall)
                    }
                    Text(formatBytes(files.sumOf { it.size }), style = MaterialTheme.typography.titleSmall)
                }
                deletion.error?.let { Text(it.message(), color = MaterialTheme.colorScheme.error) }
            }
        },
        confirmButton = {
            TextButton(
                onClick = actions.onConfirm,
                enabled = deletion.files != null && !deletion.busy,
                modifier = Modifier.testTag(DetailTags.DELETE_CONFIRM),
            ) {
                Text(
                    stringResource(R.string.delete_move_to_trash),
                    color =
                        if (deletion.files != null && !deletion.busy) {
                            MaterialTheme.colorScheme.error
                        } else {
                            MaterialTheme.colorScheme.onSurfaceVariant
                        },
                )
            }
        },
        dismissButton = {
            TextButton(onClick = actions.onDismiss, enabled = !deletion.busy) { Text(stringResource(R.string.cancel)) }
        },
    )
}

@Composable
private fun Choices(
    deletion: Deletion,
    onChoose: (Int) -> Unit,
) {
    val formats = formatsOf(deletion.items, emptyMap()).associateBy { it.item.id }
    Column {
        Text(stringResource(R.string.delete_which), style = MaterialTheme.typography.labelLarge)
        deletion.choices.forEachIndexed { index, choice ->
            val name =
                if (choice.wholeBook) {
                    stringResource(R.string.delete_whole_book)
                } else {
                    val id = choice.itemIds.single()
                    val kind = deletion.items
                        .first { it.id == id }
                        .kind
                        .label()
                    kind + (formats[id]?.number?.let { " $it" } ?: "")
                }
            Row(
                Modifier
                    .fillMaxWidth()
                    .testTag(DetailTags.deleteChoice(index))
                    .selectable(selected = index == deletion.selected, role = Role.RadioButton) { onChoose(index) }
                    .padding(vertical = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                RadioButton(selected = index == deletion.selected, onClick = null)
                Text(name)
            }
        }
    }
}
