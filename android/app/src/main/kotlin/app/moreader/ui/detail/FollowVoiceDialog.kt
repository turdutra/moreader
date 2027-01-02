package app.moreader.ui.detail

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.ui.common.formatBytes
import app.moreader.ui.common.message
import kotlinx.coroutines.delay
import kotlin.math.roundToInt

private const val POLL_MS = 3_000L

object FollowVoiceTags {
    const val DIALOG = "follow-voice"
    const val INSTALL = "follow-voice-install"
    const val CANCEL_INSTALL = "follow-voice-cancel-install"
    const val START = "follow-voice-start"
    const val STOP = "follow-voice-stop"
    const val REMOVE = "follow-voice-remove"
    const val ACCEPT = "follow-voice-accept"
    const val PROGRESS = "follow-voice-progress"
}

class FollowVoiceActions(
    val onInstall: () -> Unit,
    val onCancelInstall: () -> Unit,
    val onStart: () -> Unit,
    val onAccept: () -> Unit,
    val onRemove: () -> Unit,
    val onRefresh: () -> Unit,
    val onClose: () -> Unit,
)

/** What "Follow the voice…" in the gear opens: the model when it is missing, and where this book stands. */
@Composable
fun FollowVoiceDialog(
    state: FollowVoiceState,
    actions: FollowVoiceActions,
) {
    val alignment = state.alignment ?: return
    // Only while this dialog is on screen and something runs.
    val refresh by rememberUpdatedState(actions.onRefresh)
    LaunchedEffect(state.running) {
        while (state.running) {
            delay(POLL_MS)
            refresh()
        }
    }
    AlertDialog(
        modifier = Modifier.testTag(FollowVoiceTags.DIALOG),
        onDismissRequest = actions.onClose,
        title = { Text(stringResource(R.string.follow_title)) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(stringResource(R.string.follow_what))
                if (!alignment.modelInstalled) {
                    Model(state, actions)
                } else {
                    Alignment(state, actions)
                }
                state.error?.let { Text(it.message(), color = MaterialTheme.colorScheme.error) }
            }
        },
        confirmButton = { TextButton(onClick = actions.onClose) { Text(stringResource(R.string.follow_close)) } },
    )
}

@Composable
private fun Model(
    state: FollowVoiceState,
    actions: FollowVoiceActions,
) {
    val model = state.model ?: return
    val uri = LocalUriHandler.current
    Text(stringResource(R.string.follow_model, model.name, formatBytes(model.size)))
    TextButton(onClick = { runCatching { uri.openUri(model.licenceUrl) } }) {
        Text(stringResource(R.string.follow_licence, model.licence))
    }
    model.error?.let { Text(it, color = MaterialTheme.colorScheme.error) }
    if (model.installing) {
        Progress(model.progress, stringResource(R.string.follow_installing))
        Action(R.string.cancel, FollowVoiceTags.CANCEL_INSTALL, state.busy, actions.onCancelInstall)
    } else {
        Action(R.string.follow_install, FollowVoiceTags.INSTALL, state.busy, actions.onInstall)
    }
}

@Composable
private fun Alignment(
    state: FollowVoiceState,
    actions: FollowVoiceActions,
) {
    val alignment = state.alignment ?: return
    val matched = ((alignment.matched ?: 0.0) * 100).roundToInt()
    when (alignment.state) {
        "queued" -> {
            Text(stringResource(R.string.follow_queued))
            Action(R.string.follow_stop, FollowVoiceTags.STOP, state.busy, actions.onRemove)
        }

        "running" -> {
            Progress(alignment.progress, stringResource(R.string.follow_running))
            Action(R.string.follow_stop, FollowVoiceTags.STOP, state.busy, actions.onRemove)
        }

        "done" -> {
            Text(stringResource(R.string.follow_done, matched))
            Action(R.string.follow_remove, FollowVoiceTags.REMOVE, state.busy, actions.onRemove)
        }

        "doubtful" -> {
            Text(stringResource(R.string.follow_doubtful, matched))
            Action(R.string.follow_accept, FollowVoiceTags.ACCEPT, state.busy, actions.onAccept)
            Action(R.string.follow_remove, FollowVoiceTags.REMOVE, state.busy, actions.onRemove)
        }

        else -> {
            if (alignment.state == "failed") {
                Text(stringResource(R.string.follow_failed), color = MaterialTheme.colorScheme.error)
                alignment.error?.let { Text(it, style = MaterialTheme.typography.bodySmall) }
            }
            Action(R.string.follow_start, FollowVoiceTags.START, state.busy, actions.onStart)
        }
    }
}

@Composable
private fun Progress(
    fraction: Double?,
    label: String,
) {
    val percent = fraction?.let { (it * 100).roundToInt() }
    Text(if (percent == null) label else stringResource(R.string.follow_percent, label, percent))
    val bar = Modifier.fillMaxWidth().testTag(FollowVoiceTags.PROGRESS)
    if (fraction == null) {
        LinearProgressIndicator(bar)
    } else {
        LinearProgressIndicator(progress = { fraction.toFloat() }, modifier = bar)
    }
}

@Composable
private fun Action(
    label: Int,
    tag: String,
    busy: Boolean,
    onClick: () -> Unit,
) {
    TextButton(onClick = onClick, enabled = !busy, modifier = Modifier.testTag(tag)) { Text(stringResource(label)) }
}
