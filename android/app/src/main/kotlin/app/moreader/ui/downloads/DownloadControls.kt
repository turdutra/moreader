package app.moreader.ui.downloads

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.data.api.serverErrorRes
import app.moreader.data.db.DownloadEntity
import app.moreader.data.download.DownloadError
import app.moreader.data.download.DownloadState
import app.moreader.data.download.EnqueueResult
import app.moreader.ui.common.formatBytes
import app.moreader.ui.common.message

object DownloadTags {
    const val BUTTON = "download-button"
    const val REMOVE = "download-remove"
    const val CONFIRM = "download-confirm"
    const val PROMPT = "download-prompt"

    fun button(itemId: Long) = "$BUTTON-$itemId"
}

/** The download state of one item and what the user can do about it: download, cancel, remove, retry. */
@Composable
fun DownloadControl(
    row: DownloadEntity?,
    onDownload: () -> Unit,
    onRemove: () -> Unit,
    onRetry: () -> Unit,
    modifier: Modifier = Modifier,
    itemId: Long = row?.itemId ?: 0,
) {
    Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        when (row?.state) {
            null -> {
                OutlinedButton(onClick = onDownload, modifier = Modifier.testTag(DownloadTags.button(itemId))) {
                    Text(stringResource(R.string.download_action))
                }
            }

            DownloadState.COMPLETE -> {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(
                        stringResource(R.string.download_done, formatBytes(row.bytes)) +
                            if (row.removeWhenClosed) "\n" + stringResource(R.string.download_remove_on_close) else "",
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.primary,
                        modifier = Modifier.weight(1f),
                    )
                    TextButton(onClick = onRemove, modifier = Modifier.testTag(DownloadTags.REMOVE)) {
                        Text(stringResource(R.string.download_remove))
                    }
                }
            }

            DownloadState.FAILED -> {
                Text(
                    stringResource(R.string.download_failed, downloadErrorText(row.error)),
                    color = MaterialTheme.colorScheme.error,
                    style = MaterialTheme.typography.bodySmall,
                )
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    OutlinedButton(onClick = onRetry) { Text(stringResource(R.string.retry)) }
                    TextButton(onClick = onRemove) { Text(stringResource(R.string.download_remove)) }
                }
            }

            else -> {
                // queued or running
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (row.state == DownloadState.QUEUED) {
                        Text(
                            queuedText(row),
                            style = MaterialTheme.typography.bodyMedium,
                            modifier = Modifier.weight(1f),
                        )
                    } else {
                        Text(downloadProgressText(row), style = MaterialTheme.typography.bodyMedium, modifier = Modifier.weight(1f))
                    }
                    TextButton(onClick = onRemove) { Text(stringResource(R.string.cancel)) }
                }
                if (row.totalBytes > 0) {
                    LinearProgressIndicator(
                        progress = { (row.bytes.toFloat() / row.totalBytes).coerceIn(0f, 1f) },
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
            }
        }
    }
}

/** Why a download failed: our words for a code, the message as it came otherwise. */
@Composable
fun downloadErrorText(error: String?): String {
    val res =
        when (error) {
            DownloadError.FILES_MISMATCH -> R.string.download_error_files_mismatch
            DownloadError.SIGNED_OUT -> R.string.download_error_signed_out
            DownloadError.NETWORK -> R.string.download_error_network
            DownloadError.RESUME_REFUSED -> R.string.download_error_resume_refused
            DownloadError.STOPPED_EARLY -> R.string.download_error_stopped_early
            DownloadError.SIZE_MISMATCH -> R.string.download_error_size_mismatch
            DownloadError.NO_SPACE -> R.string.download_error_no_space
            DownloadError.UNREADABLE_ANSWER -> R.string.download_error_unreadable_answer
            else -> serverErrorRes(error)
        }
    return res?.let { stringResource(it) } ?: error.orEmpty()
}

/** Why a queued download has not started. */
@Composable
fun queuedText(row: DownloadEntity): String =
    stringResource(
        when (row.error) {
            null -> R.string.download_queued
            DownloadState.WAITING_FOR_WIFI -> R.string.download_waiting_wifi
            else -> R.string.download_waiting_network
        },
    )

@Composable
fun downloadProgressText(row: DownloadEntity): String =
    if (row.totalBytes > 0) {
        stringResource(R.string.download_progress, formatBytes(row.bytes), formatBytes(row.totalBytes))
    } else {
        stringResource(R.string.download_progress_unknown, formatBytes(row.bytes))
    }

/** The dialogs of a [DownloadPrompt]: planning spinner, the size confirmation, the result. */
@Composable
fun DownloadPromptDialog(
    prompt: DownloadPrompt?,
    onConfirm: () -> Unit,
    onDismiss: () -> Unit,
) {
    when (prompt) {
        null -> {
            Unit
        }

        DownloadPrompt.Planning -> {
            AlertDialog(
                onDismissRequest = onDismiss,
                confirmButton = {},
                dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.cancel)) } },
                title = { Text(stringResource(R.string.download_planning)) },
                text = { CircularProgressIndicator(Modifier.padding(8.dp)) },
            )
        }

        is DownloadPrompt.Confirm -> {
            val count = prompt.plan.items.size
            AlertDialog(
                modifier = Modifier.testTag(DownloadTags.PROMPT),
                onDismissRequest = onDismiss,
                title = { Text(pluralStringResource(R.plurals.download_confirm_title, count, count)) },
                text = {
                    Text(
                        stringResource(R.string.download_confirm_body, formatBytes(prompt.plan.totalBytes)) +
                            if (prompt.plan.alreadyThere >
                                0
                            ) {
                                "\n" + stringResource(R.string.download_confirm_skipped, prompt.plan.alreadyThere)
                            } else {
                                ""
                            },
                    )
                },
                confirmButton = {
                    TextButton(onClick = onConfirm, modifier = Modifier.testTag(DownloadTags.CONFIRM)) {
                        Text(stringResource(R.string.download_action))
                    }
                },
                dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.cancel)) } },
            )
        }

        is DownloadPrompt.Done -> {
            val text =
                when (val r = prompt.result) {
                    is EnqueueResult.Queued -> {
                        pluralStringResource(R.plurals.download_queued_items, r.count, r.count)
                    }

                    EnqueueResult.NothingToDo -> {
                        if (prompt.alreadyThere >
                            0
                        ) {
                            stringResource(R.string.download_nothing_new)
                        } else {
                            stringResource(R.string.download_nothing)
                        }
                    }

                    is EnqueueResult.OverLimit -> {
                        stringResource(R.string.download_over_limit, formatBytes(r.needed), formatBytes(r.limit), formatBytes(r.used))
                    }

                    is EnqueueResult.NoSpace -> {
                        stringResource(R.string.download_no_space, formatBytes(r.needed), formatBytes(r.free))
                    }
                }
            AlertDialog(
                onDismissRequest = onDismiss,
                confirmButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.ok)) } },
                text = { Text(text) },
            )
        }

        is DownloadPrompt.Failed -> {
            AlertDialog(
                onDismissRequest = onDismiss,
                confirmButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.ok)) } },
                title = { Text(stringResource(R.string.download_planning_failed)) },
                text = { Text(prompt.error.message()) },
            )
        }
    }
}
