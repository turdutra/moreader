package app.moreader.crash

import android.content.ActivityNotFoundException
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.data.export.AnnotationExporter
import app.moreader.ui.annotations.shareIntent
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.IOException

/** The start of the newest report, and Share (all of them, as one text file) or Delete. */
@Composable
fun CrashReportsDialog(
    crashes: CrashLog,
    onDismiss: () -> Unit,
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val preview by produceState("") { value = withContext(Dispatchers.IO) { crashes.preview().orEmpty() } }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.crash_reports)) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Text(stringResource(R.string.crash_reports_body))
                Text(preview, style = MaterialTheme.typography.bodySmall, fontFamily = FontFamily.Monospace)
            }
        },
        confirmButton = {
            Row {
                TextButton(
                    onClick = {
                        scope.launch {
                            withContext(Dispatchers.IO) { crashes.clear() }
                            onDismiss()
                        }
                    },
                ) { Text(stringResource(R.string.crash_reports_delete)) }
                TextButton(
                    onClick = {
                        scope.launch {
                            try {
                                val file = withContext(Dispatchers.IO) { crashes.export(AnnotationExporter.dir(context.cacheDir)) }
                                context.startActivity(shareIntent(context, file, "text/plain"))
                            } catch (_: IOException) {
                                // No room for the copy: the reports stay, so it can be tried again.
                            } catch (_: ActivityNotFoundException) {
                                // Nothing to share with.
                            }
                            onDismiss()
                        }
                    },
                ) { Text(stringResource(R.string.export_share)) }
            }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.cancel)) } },
    )
}
