package app.moreader.ui.shelves

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.Checkbox
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.data.library.ShelfChoice

object ShelfTags {
    const val SHEET = "shelf-sheet"
    const val NEW_NAME = "shelf-new-name"
    const val NEW_CREATE = "shelf-new-create"

    fun choice(id: Long) = "shelf-choice-$id"
}

/** The shelves to tick, or to pick one of, and a field for a new one. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ShelfPickerSheet(
    title: String,
    shelves: List<ShelfChoice>,
    /** The ticked ones; null: a tap picks one. */
    ticked: Set<Long>?,
    onPick: (ShelfChoice, add: Boolean) -> Unit,
    onNew: (String) -> Unit,
    onDismiss: () -> Unit,
) {
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)) {
        ShelfPickerContent(title, shelves, ticked, onPick, onNew)
    }
}

@Composable
fun ShelfPickerContent(
    title: String,
    shelves: List<ShelfChoice>,
    ticked: Set<Long>?,
    onPick: (ShelfChoice, add: Boolean) -> Unit,
    onNew: (String) -> Unit,
    modifier: Modifier = Modifier,
) {
    var name by rememberSaveable { mutableStateOf("") }
    Column(
        modifier
            .fillMaxWidth()
            .imePadding()
            .padding(horizontal = 16.dp)
            .testTag(ShelfTags.SHEET),
    ) {
        Text(title, style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(bottom = 8.dp))
        LazyColumn(Modifier.weight(1f, fill = false)) {
            items(shelves, key = { it.id }) { shelf ->
                val on = ticked != null && shelf.id in ticked
                Row(
                    Modifier
                        .fillMaxWidth()
                        .testTag(ShelfTags.choice(shelf.id))
                        .toggleable(on, role = if (ticked != null) Role.Checkbox else Role.Button) { onPick(shelf, it) }
                        .padding(vertical = 10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    if (ticked != null) Checkbox(checked = on, onCheckedChange = null)
                    Text(shelf.name, style = MaterialTheme.typography.bodyLarge)
                }
            }
        }
        Row(Modifier.padding(vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            OutlinedTextField(
                value = name,
                onValueChange = { name = it },
                singleLine = true,
                label = { Text(stringResource(R.string.shelf_new)) },
                modifier = Modifier.weight(1f).testTag(ShelfTags.NEW_NAME),
            )
            TextButton(
                onClick = {
                    onNew(name)
                    name = ""
                },
                enabled = name.isNotBlank(),
                modifier = Modifier.testTag(ShelfTags.NEW_CREATE),
            ) {
                Text(stringResource(R.string.ok))
            }
        }
    }
}
