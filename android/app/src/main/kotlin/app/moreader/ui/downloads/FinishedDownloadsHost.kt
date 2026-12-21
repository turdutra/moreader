package app.moreader.ui.downloads

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Checkbox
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
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import app.moreader.R
import app.moreader.data.download.FinishedDownload
import app.moreader.data.download.FinishedDownloads
import app.moreader.data.download.OpenBooks
import app.moreader.data.phone.PhoneIds
import app.moreader.ui.common.formatBytes
import kotlinx.coroutines.launch

object FinishedTags {
    const val REMOVE = "finished-remove"
    const val KEEP = "finished-keep"
    const val DONT_ASK = "finished-dont-ask"
}

/**
 * What a finished, downloaded book shows: the question ("Ask"), or the snackbar with Undo ("Remove the download"),
 * after which the files go.
 */
@Composable
fun FinishedDownloadsHost(
    finished: FinishedDownloads,
    modifier: Modifier = Modifier,
) {
    val ask by finished.ask.collectAsStateWithLifecycle()
    val undo by finished.undo.collectAsStateWithLifecycle()
    // Outlives the effect below: answering changes what the effect is keyed on.
    val scope = rememberCoroutineScope()
    ask.firstOrNull()?.let { entry ->
        FinishedDialog(entry) { remove, dontAskAgain -> scope.launch { finished.answer(remove, dontAskAgain) } }
    }
    val snackbar = remember { SnackbarHostState() }
    val next = undo.firstOrNull()
    val removed =
        if (next?.itemIds?.all(PhoneIds::isPhone) == true) R.string.phone_finished_removed else R.string.finished_removed
    val message = stringResource(removed, next?.title.orEmpty())
    val undoLabel = stringResource(R.string.finished_undo)
    LaunchedEffect(next) {
        if (next == null) return@LaunchedEffect
        val result = snackbar.showSnackbar(message, undoLabel, withDismissAction = true, duration = SnackbarDuration.Long)
        scope.launch { if (result == SnackbarResult.ActionPerformed) finished.undo(next) else finished.commit(next) }
    }
    SnackbarHost(snackbar, modifier)
}

@Composable
private fun FinishedDialog(
    entry: FinishedDownload,
    onAnswer: (remove: Boolean, dontAskAgain: Boolean) -> Unit,
) {
    var dontAsk by remember(entry) { mutableStateOf(false) }
    AlertDialog(
        // Back or a tap outside keeps the files and changes no setting.
        onDismissRequest = { onAnswer(false, false) },
        title = {
            val phone = entry.itemIds.all(PhoneIds::isPhone)
            Text(stringResource(if (phone) R.string.phone_remove_title else R.string.finished_ask_title))
        },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                val body =
                    if (entry.itemIds.all(PhoneIds::isPhone)) R.string.phone_finished_ask_body else R.string.finished_ask_body
                Text(stringResource(body, entry.title, formatBytes(entry.bytes)))
                Row(
                    Modifier
                        .fillMaxWidth()
                        .testTag(FinishedTags.DONT_ASK)
                        .toggleable(dontAsk, role = Role.Checkbox) { dontAsk = it },
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Checkbox(checked = dontAsk, onCheckedChange = null)
                    Text(stringResource(R.string.finished_dont_ask))
                }
            }
        },
        confirmButton = {
            TextButton(onClick = { onAnswer(true, dontAsk) }, modifier = Modifier.testTag(FinishedTags.REMOVE)) {
                Text(stringResource(R.string.finished_remove))
            }
        },
        dismissButton = {
            TextButton(onClick = { onAnswer(false, dontAsk) }, modifier = Modifier.testTag(FinishedTags.KEEP)) {
                Text(stringResource(R.string.finished_keep))
            }
        },
    )
}

/** Holds a book as open for as long as its screen is in the back stack (a rotation does not close it). */
private class OpenBookHold(
    private val release: () -> Unit,
) : ViewModel() {
    override fun onCleared() = release()
}

/** In a reader's route: the item counts as open until the route is left. */
@Composable
fun TrackOpenBook(
    openBooks: OpenBooks?,
    itemId: Long,
) {
    if (openBooks == null) return
    viewModel<ViewModel>(
        key = "open-$itemId",
        factory = viewModelFactory { initializer<ViewModel> { OpenBookHold(openBooks.hold(itemId)) } },
    )
}
