package app.moreader.ui.onboarding

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.TextObfuscationMode
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedSecureTextField
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.data.net.ServerUrl
import app.moreader.data.net.ServerUrlResult
import app.moreader.data.repo.LoadError
import app.moreader.ui.common.LogoImage
import app.moreader.ui.common.message
import app.moreader.ui.common.serverText
import okhttp3.HttpUrl

object OnboardingTags {
    const val URL_FIELD = "server-url"
    const val CHECK_SERVER = "check-server"
    const val CONTINUE = "server-continue"
    const val USERNAME = "login-username"
    const val PASSWORD = "login-password"
    const val DEVICE_NAME = "login-device"
    const val SIGN_IN = "login-submit"
    const val HAVE_INVITE = "have-invite"
}

class OnboardingActions(
    val onUrlChange: (String) -> Unit,
    val onCheckServer: () -> Unit,
    val onConfirmCleartext: () -> Unit,
    val onDismissCleartext: () -> Unit,
    val onContinue: () -> Unit,
    val onBack: () -> Unit,
    val onUsernameChange: (String) -> Unit,
    val onPasswordChange: (String) -> Unit,
    val onDeviceNameChange: (String) -> Unit,
    val onLogin: () -> Unit,
    /** "I have an invite link" (ADR 0021). */
    val onInvite: () -> Unit = {},
)

@Composable
fun OnboardingScreen(
    state: OnboardingState,
    actions: OnboardingActions,
    modifier: Modifier = Modifier,
) {
    OnboardingFrame(modifier) {
        when (state.step) {
            OnboardingStep.Server -> ServerStep(state, actions)
            OnboardingStep.Login -> LoginStep(state, actions)
        }
    }
    BackHandler(enabled = state.step == OnboardingStep.Login, onBack = actions.onBack)
    state.confirmCleartextFor?.let { url ->
        CleartextDialog(url, onConfirm = actions.onConfirmCleartext, onDismiss = actions.onDismissCleartext)
    }
}

/** The page every onboarding step sits on: the logo above one narrow column. */
@Composable
internal fun OnboardingFrame(
    modifier: Modifier = Modifier,
    content: @Composable ColumnScope.() -> Unit,
) {
    Surface(modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
            Column(
                modifier =
                    Modifier
                        .windowInsetsPadding(WindowInsets.safeDrawing)
                        .imePadding()
                        .verticalScroll(rememberScrollState())
                        .padding(horizontal = 24.dp, vertical = 16.dp)
                        .widthIn(max = 480.dp)
                        .fillMaxWidth(),
                verticalArrangement = Arrangement.spacedBy(16.dp),
            ) {
                LogoImage(Modifier.align(Alignment.CenterHorizontally).height(96.dp))
                content()
            }
        }
    }
}

/** "Use an unencrypted connection?" for an http:// server that was not confirmed yet. */
@Composable
internal fun CleartextDialog(
    url: HttpUrl,
    onConfirm: () -> Unit,
    onDismiss: () -> Unit,
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.cleartext_title)) },
        text = {
            Text(
                stringResource(R.string.cleartext_body, ServerUrl.display(url), ServerUrl.hostKey(url)),
                modifier = Modifier.verticalScroll(rememberScrollState()),
            )
        },
        confirmButton = {
            TextButton(onClick = onConfirm) { Text(stringResource(R.string.cleartext_confirm)) }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) { Text(stringResource(R.string.cancel)) }
        },
    )
}

@Composable
private fun ServerStep(
    state: OnboardingState,
    actions: OnboardingActions,
) {
    Text(stringResource(R.string.server_title), style = MaterialTheme.typography.headlineSmall)
    Text(
        stringResource(R.string.server_intro),
        style = MaterialTheme.typography.bodyMedium,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
    )
    OutlinedTextField(
        value = state.urlInput,
        onValueChange = actions.onUrlChange,
        label = { Text(stringResource(R.string.server_url_label)) },
        placeholder = { Text(stringResource(R.string.server_url_hint)) },
        singleLine = true,
        isError = state.urlProblem != null,
        supportingText = state.urlProblem?.let { problem -> { Text(urlProblemText(problem)) } },
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, imeAction = ImeAction.Go),
        keyboardActions = KeyboardActions(onGo = { actions.onCheckServer() }),
        modifier = Modifier.fillMaxWidth().testTag(OnboardingTags.URL_FIELD),
    )

    if (state.serverNotNotified) {
        Text(
            stringResource(R.string.sign_out_not_notified),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.error,
        )
    }

    val server = state.server
    if (server == null) {
        Button(
            onClick = actions.onCheckServer,
            enabled = !state.checking && state.urlInput.isNotBlank(),
            modifier = Modifier.fillMaxWidth().testTag(OnboardingTags.CHECK_SERVER),
        ) {
            if (state.checking) {
                CircularProgressIndicator(Modifier.height(18.dp), strokeWidth = 2.dp)
                Spacer(Modifier.padding(end = 8.dp))
                Text(stringResource(R.string.server_checking))
            } else {
                Text(stringResource(R.string.server_check))
            }
        }
    } else {
        ServerCard(server, setupRequired = server.info.setupRequired)
        if (server.info.setupRequired) {
            Button(onClick = actions.onCheckServer, modifier = Modifier.fillMaxWidth()) {
                Text(stringResource(R.string.server_recheck))
            }
        } else {
            Button(
                onClick = actions.onContinue,
                modifier = Modifier.fillMaxWidth().testTag(OnboardingTags.CONTINUE),
            ) { Text(stringResource(R.string.server_continue)) }
        }
    }
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.Center) {
        TextButton(onClick = actions.onInvite, modifier = Modifier.testTag(OnboardingTags.HAVE_INVITE)) {
            Text(stringResource(R.string.invite_have_link))
        }
    }
}

@Composable
private fun ServerCard(
    server: VerifiedServer,
    setupRequired: Boolean,
) {
    Card(colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainer)) {
        Column(Modifier.fillMaxWidth().padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(stringResource(R.string.server_found, server.info.name), style = MaterialTheme.typography.titleMedium)
            Text(
                stringResource(
                    R.string.server_version,
                    server.info.version,
                    stringResource(
                        if (server.cleartext) R.string.server_unencrypted_badge else R.string.server_encrypted_badge,
                    ),
                ),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            if (setupRequired) {
                Spacer(Modifier.height(4.dp))
                Text(
                    stringResource(R.string.server_setup_required, ServerUrl.display(server.url)),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.error,
                )
            }
        }
    }
}

@Composable
private fun LoginStep(
    state: OnboardingState,
    actions: OnboardingActions,
) {
    Text(stringResource(R.string.login_title), style = MaterialTheme.typography.headlineSmall)
    state.server?.let {
        Text(
            stringResource(R.string.login_to, "${it.info.name} (${ServerUrl.display(it.url)})"),
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
    if (state.sessionEnded) {
        Text(
            stringResource(R.string.login_session_ended),
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.error,
        )
    }
    OutlinedTextField(
        value = state.username,
        onValueChange = actions.onUsernameChange,
        label = { Text(stringResource(R.string.login_username)) },
        singleLine = true,
        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Next),
        modifier = Modifier.fillMaxWidth().testTag(OnboardingTags.USERNAME),
    )
    PasswordField(
        initial = state.password,
        onValueChange = actions.onPasswordChange,
        label = stringResource(R.string.login_password),
        modifier = Modifier.testTag(OnboardingTags.PASSWORD),
    )
    OutlinedTextField(
        value = state.deviceName,
        onValueChange = actions.onDeviceNameChange,
        label = { Text(stringResource(R.string.login_device_name)) },
        supportingText = { Text(stringResource(R.string.login_device_name_hint)) },
        singleLine = true,
        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Go),
        keyboardActions = KeyboardActions(onGo = { actions.onLogin() }),
        modifier = Modifier.fillMaxWidth().testTag(OnboardingTags.DEVICE_NAME),
    )
    state.loginProblem?.let {
        Text(loginProblemText(it), color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium)
    }
    Button(
        onClick = actions.onLogin,
        enabled = state.username.isNotBlank() && state.password.isNotEmpty() && !state.loggingIn,
        modifier = Modifier.fillMaxWidth().testTag(OnboardingTags.SIGN_IN),
    ) {
        if (state.loggingIn) {
            CircularProgressIndicator(Modifier.height(18.dp), strokeWidth = 2.dp)
            Spacer(Modifier.padding(end = 8.dp))
            Text(stringResource(R.string.login_submitting))
        } else {
            Text(stringResource(R.string.login_submit))
        }
    }
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.Center) {
        TextButton(onClick = actions.onBack) { Text(stringResource(R.string.login_change_server)) }
    }
}

/** A secure field: no copying out of it, and screen readers do not read the password. */
@Composable
internal fun PasswordField(
    initial: String,
    onValueChange: (String) -> Unit,
    label: String,
    modifier: Modifier = Modifier,
) {
    var showPassword by rememberSaveable { mutableStateOf(false) }
    val password = rememberTextFieldState(initial)
    LaunchedEffect(password) {
        snapshotFlow { password.text.toString() }.collect { onValueChange(it) }
    }
    OutlinedSecureTextField(
        state = password,
        label = { Text(label) },
        textObfuscationMode = if (showPassword) TextObfuscationMode.Visible else TextObfuscationMode.RevealLastTyped,
        trailingIcon = {
            TextButton(onClick = { showPassword = !showPassword }) {
                Text(
                    stringResource(if (showPassword) R.string.login_hide_password else R.string.login_show_password),
                    style = MaterialTheme.typography.labelSmall,
                )
            }
        },
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password, imeAction = ImeAction.Next),
        modifier = modifier.fillMaxWidth(),
    )
}

@Composable
private fun urlProblemText(problem: UrlProblem): String =
    when (problem) {
        is UrlProblem.Invalid -> {
            stringResource(
                when (problem.reason) {
                    ServerUrlResult.Reason.Empty -> R.string.url_error_empty
                    ServerUrlResult.Reason.UnsupportedScheme -> R.string.url_error_scheme
                    ServerUrlResult.Reason.Malformed -> R.string.url_error_malformed
                    ServerUrlResult.Reason.HasCredentials -> R.string.url_error_credentials
                    ServerUrlResult.Reason.HasQueryOrFragment -> R.string.url_error_query
                },
            )
        }

        is UrlProblem.NotMoreader -> {
            stringResource(R.string.url_error_not_moreader, problem.address)
        }

        is UrlProblem.Unreachable -> {
            when (val error = problem.error) {
                LoadError.Offline -> {
                    stringResource(R.string.url_error_offline, problem.address)
                }

                is LoadError.Server -> {
                    stringResource(R.string.url_error_server, "${error.status} ${serverText(error.code, error.message)}".trim())
                }

                else -> {
                    error.message()
                }
            }
        }
    }

@Composable
private fun loginProblemText(problem: LoginProblem): String =
    when (problem) {
        LoginProblem.WrongCredentials -> {
            stringResource(R.string.login_error_credentials)
        }

        is LoginProblem.TooManyAttempts -> {
            problem.retryAfterSeconds?.let { pluralStringResource(R.plurals.login_error_too_many, it.toInt(), it.toInt()) }
                ?: stringResource(R.string.login_error_too_many_unknown)
        }

        LoginProblem.ServerBusy -> {
            stringResource(R.string.login_error_busy)
        }

        LoginProblem.Offline -> {
            stringResource(R.string.login_error_offline)
        }

        is LoginProblem.Blocked -> {
            stringResource(R.string.login_error_blocked, problem.hostKey)
        }

        LoginProblem.StorageFailed -> {
            stringResource(R.string.login_error_storage)
        }

        is LoginProblem.Other -> {
            stringResource(R.string.login_error_other, serverText(problem.code, problem.message))
        }

        LoginProblem.Unexpected -> {
            stringResource(R.string.login_error_unexpected)
        }
    }
