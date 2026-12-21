package app.moreader.update

import android.content.ActivityNotFoundException
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.annotation.StringRes
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.DialogProperties
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.moreader.R

class UpdateActions(
    val onUpdate: () -> Unit = {},
    val onLater: () -> Unit = {},
    val onCancelDownload: () -> Unit = {},
    val onOpenSettings: () -> Unit = {},
    val onConfirm: () -> Unit = {},
    val onDismiss: () -> Unit = {},
)

/** The update dialog over whatever screen is shown, and the two system pages it leads to. */
@Composable
fun UpdateHost(controller: UpdateController) {
    val state by controller.state.collectAsStateWithLifecycle()
    val context = LocalContext.current
    val settings =
        rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { controller.permissionReturned() }

    fun openConfirmation(confirm: UpdateState.Confirm) {
        controller.confirmationOpened()
        try {
            context.startActivity(confirm.intent)
        } catch (_: ActivityNotFoundException) {
            controller.systemPageMissing()
        } catch (_: SecurityException) {
            controller.systemPageMissing()
        }
    }

    val current = state
    LaunchedEffect(current) {
        if (current is UpdateState.Confirm && !current.opened) openConfirmation(current)
    }
    UpdateDialog(
        current,
        UpdateActions(
            onUpdate = controller::update,
            onLater = controller::later,
            onCancelDownload = controller::cancelDownload,
            onOpenSettings = {
                try {
                    settings.launch(unknownSourcesSettings(context))
                } catch (_: ActivityNotFoundException) {
                    controller.systemPageMissing()
                }
            },
            onConfirm = { (current as? UpdateState.Confirm)?.let(::openConfirmation) },
            onDismiss = controller::dismiss,
        ),
    )
}

@StringRes
fun UpdateError.message(): Int =
    when (this) {
        UpdateError.Offline -> R.string.update_error_offline
        UpdateError.RateLimited -> R.string.update_error_rate_limited
        UpdateError.Server -> R.string.update_error_server
        UpdateError.NoRelease -> R.string.update_error_no_release
        UpdateError.NoApkForDevice -> R.string.update_error_no_apk
        UpdateError.NoDigest -> R.string.update_error_no_digest
        UpdateError.DigestMismatch -> R.string.update_error_digest_mismatch
        UpdateError.Storage -> R.string.update_error_storage
        UpdateError.NotAPackage -> R.string.update_error_not_a_package
        UpdateError.WrongPackage -> R.string.update_error_wrong_package
        UpdateError.WrongSignature -> R.string.update_error_wrong_signature
        UpdateError.NotNewer -> R.string.update_error_not_newer
        UpdateError.Install -> R.string.update_error_install
    }

@Composable
fun UpdateDialog(
    state: UpdateState,
    actions: UpdateActions,
) {
    when (state) {
        UpdateState.Idle -> {}

        UpdateState.Checking -> {
            Message(stringResource(R.string.update_checking), actions.onDismiss, R.string.cancel)
        }

        UpdateState.UpToDate -> {
            Message(stringResource(R.string.update_up_to_date), actions.onDismiss, R.string.ok)
        }

        is UpdateState.Available -> {
            AlertDialog(
                onDismissRequest = actions.onDismiss,
                title = { Text(stringResource(R.string.update_available_title, state.update.version.toString())) },
                text = {
                    if (state.update.notes.isNotEmpty()) {
                        Text(state.update.notes, Modifier.heightIn(max = 320.dp).verticalScroll(rememberScrollState()))
                    }
                },
                confirmButton = { TextButton(onClick = actions.onUpdate) { Text(stringResource(R.string.update_now)) } },
                dismissButton = { TextButton(onClick = actions.onLater) { Text(stringResource(R.string.update_later)) } },
            )
        }

        is UpdateState.Downloading -> {
            AlertDialog(
                onDismissRequest = {},
                properties = DialogProperties(dismissOnBackPress = false, dismissOnClickOutside = false),
                title = { Text(stringResource(R.string.update_downloading, state.update.version.toString())) },
                text = {
                    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        if (state.total > 0) {
                            val fraction = (state.received.toFloat() / state.total).coerceIn(0f, 1f)
                            LinearProgressIndicator(progress = { fraction }, modifier = Modifier.fillMaxWidth())
                            Text(stringResource(R.string.update_percent, (fraction * 100).toInt()))
                        } else {
                            LinearProgressIndicator(Modifier.fillMaxWidth())
                        }
                    }
                },
                confirmButton = { TextButton(onClick = actions.onCancelDownload) { Text(stringResource(R.string.cancel)) } },
            )
        }

        is UpdateState.NeedsPermission -> {
            Choice(
                title = stringResource(R.string.update_permission_title),
                body = stringResource(R.string.update_permission_body),
                confirm = R.string.update_permission_settings,
                onConfirm = actions.onOpenSettings,
                onDismiss = actions.onDismiss,
            )
        }

        is UpdateState.Installing -> {
            Message(stringResource(R.string.update_installing), actions.onDismiss, R.string.update_close)
        }

        is UpdateState.Confirm -> {
            Choice(
                title = stringResource(R.string.update_confirm_title, state.update.version.toString()),
                body = stringResource(R.string.update_confirm_body),
                confirm = R.string.update_confirm_continue,
                onConfirm = actions.onConfirm,
                onDismiss = actions.onDismiss,
            )
        }

        is UpdateState.Failed -> {
            val words = stringResource(state.error.message())
            Message(if (state.detail.isNullOrBlank()) words else "$words\n\n${state.detail}", actions.onDismiss, R.string.ok)
        }
    }
}

@Composable
private fun Message(
    text: String,
    onDismiss: () -> Unit,
    @StringRes button: Int,
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.update_title)) },
        text = { Text(text) },
        confirmButton = { TextButton(onClick = onDismiss) { Text(stringResource(button)) } },
    )
}

@Composable
private fun Choice(
    title: String,
    body: String,
    @StringRes confirm: Int,
    onConfirm: () -> Unit,
    onDismiss: () -> Unit,
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(title) },
        text = { Text(body) },
        confirmButton = { TextButton(onClick = onConfirm) { Text(stringResource(confirm)) } },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.cancel)) } },
    )
}
