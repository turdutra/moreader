package app.moreader.ui.annotations

import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Row
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.core.content.FileProvider
import app.moreader.R
import app.moreader.ui.common.message
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File

object ExportTags {
    const val DIALOG = "export-dialog"
    const val SHARE = "export-share"
    const val SAVE = "export-save"
}

private const val MARKDOWN = "text/markdown"

/** The Android share sheet for [file], readable by the chosen app only and only this once. */
fun shareIntent(
    context: Context,
    file: File,
    type: String = MARKDOWN,
): Intent {
    val uri = FileProvider.getUriForFile(context, "${context.packageName}.exports", file)
    val send =
        Intent(Intent.ACTION_SEND)
            .setType(type)
            .putExtra(Intent.EXTRA_STREAM, uri)
            .putExtra(Intent.EXTRA_SUBJECT, file.nameWithoutExtension)
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    send.clipData = ClipData.newRawUri(file.name, uri)
    return Intent.createChooser(send, null)
}

/** Writes [file] where the user picked (Storage Access Framework). */
suspend fun saveTo(
    context: Context,
    file: File,
    target: Uri,
) = withContext(Dispatchers.IO) {
    runCatching {
        context.contentResolver.openOutputStream(target, "wt")?.use { out -> file.inputStream().use { it.copyTo(out) } }
    }
}

/** What happens after "Export as Markdown": wait, then share or save. */
@Composable
fun ExportDialog(
    state: ExportState,
    onDismiss: () -> Unit,
    /** What "Save to" offers the file as. */
    mime: String = MARKDOWN,
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val save =
        rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument(mime)) { target ->
            val file = (state as? ExportState.Ready)?.file
            if (target != null && file != null) {
                scope.launch {
                    saveTo(context, file, target)
                    onDismiss()
                }
            }
        }
    if (state == ExportState.Idle) return
    AlertDialog(
        modifier = Modifier.testTag(ExportTags.DIALOG),
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.export_title)) },
        text = {
            when (state) {
                is ExportState.Working -> CircularProgressIndicator()
                is ExportState.Failed -> Text(state.error.message())
                is ExportState.Ready -> Text(state.file.name)
                ExportState.Idle -> Unit
            }
        },
        confirmButton = {
            if (state is ExportState.Ready) {
                Row {
                    TextButton(
                        onClick = {
                            try {
                                save.launch(state.file.name)
                            } catch (_: ActivityNotFoundException) {
                                onDismiss()
                            }
                        },
                        modifier = Modifier.testTag(ExportTags.SAVE),
                    ) { Text(stringResource(R.string.export_save)) }
                    TextButton(
                        onClick = {
                            context.startActivity(shareIntent(context, state.file, mime))
                            onDismiss()
                        },
                        modifier = Modifier.testTag(ExportTags.SHARE),
                    ) { Text(stringResource(R.string.export_share)) }
                }
            }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.cancel)) } },
    )
}
