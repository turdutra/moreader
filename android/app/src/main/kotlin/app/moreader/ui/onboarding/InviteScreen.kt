package app.moreader.ui.onboarding

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.data.net.ServerUrl
import app.moreader.ui.common.serverText

object InviteTags {
    const val LINK_FIELD = "invite-link"
    const val CHECK = "invite-check"
    const val USERNAME = "invite-username"
    const val PASSWORD = "invite-password"
    const val AGAIN = "invite-password-again"
    const val CREATE = "invite-create"
}

class InviteActions(
    val onLinkChange: (String) -> Unit,
    val onCheck: () -> Unit,
    val onConfirmCleartext: () -> Unit,
    val onDismissCleartext: () -> Unit,
    val onBackToLink: () -> Unit,
    /** Leave the invite flow. */
    val onClose: () -> Unit,
    val onUsernameChange: (String) -> Unit,
    val onPasswordChange: (String) -> Unit,
    val onAgainChange: (String) -> Unit,
    val onDeviceNameChange: (String) -> Unit,
    val onCreate: () -> Unit,
)

/** Onboarding with an invite link (ADR 0021): the link first, then the new account. */
@Composable
fun InviteScreen(
    state: InviteState,
    actions: InviteActions,
    modifier: Modifier = Modifier,
) {
    OnboardingFrame(modifier) {
        if (state.invite == null) LinkStep(state, actions) else AccountStep(state, state.invite, actions)
    }
    BackHandler(onBack = if (state.invite == null) actions.onClose else actions.onBackToLink)
    state.confirmCleartextFor?.let { url ->
        CleartextDialog(url, onConfirm = actions.onConfirmCleartext, onDismiss = actions.onDismissCleartext)
    }
}

@Composable
private fun LinkStep(
    state: InviteState,
    actions: InviteActions,
) {
    Text(stringResource(R.string.invite_link_title), style = MaterialTheme.typography.headlineSmall)
    Text(
        stringResource(R.string.invite_link_intro),
        style = MaterialTheme.typography.bodyMedium,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
    )
    OutlinedTextField(
        value = state.linkInput,
        onValueChange = actions.onLinkChange,
        label = { Text(stringResource(R.string.invite_link_label)) },
        maxLines = 4,
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, imeAction = ImeAction.Go),
        keyboardActions = KeyboardActions(onGo = { actions.onCheck() }),
        modifier = Modifier.fillMaxWidth().testTag(InviteTags.LINK_FIELD),
    )
    state.problem?.let { Problem(it) }
    Button(
        onClick = actions.onCheck,
        enabled = !state.checking && state.linkInput.isNotBlank(),
        modifier = Modifier.fillMaxWidth().testTag(InviteTags.CHECK),
    ) {
        Busy(state.checking, R.string.invite_checking, R.string.invite_check)
    }
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.Center) {
        TextButton(onClick = actions.onClose) { Text(stringResource(R.string.invite_cancel)) }
    }
}

@Composable
private fun AccountStep(
    state: InviteState,
    invite: OpenInvite,
    actions: InviteActions,
) {
    Text(stringResource(R.string.invite_account_title), style = MaterialTheme.typography.headlineSmall)
    // Which server the account is made on: the link may have come from anywhere. The address comes first on its own
    // line; the name is the server's own words (it could pretend to be another address), so it is one short line after.
    Text(
        stringResource(R.string.login_to, ServerUrl.display(invite.link.server)),
        style = MaterialTheme.typography.bodyMedium,
    )
    Text(
        invite.info.name,
        style = MaterialTheme.typography.bodySmall,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
    )
    OutlinedTextField(
        value = state.username,
        onValueChange = actions.onUsernameChange,
        label = { Text(stringResource(R.string.login_username)) },
        singleLine = true,
        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Next),
        modifier = Modifier.fillMaxWidth().testTag(InviteTags.USERNAME),
    )
    PasswordField(
        initial = state.password,
        onValueChange = actions.onPasswordChange,
        label = stringResource(R.string.login_password),
        modifier = Modifier.testTag(InviteTags.PASSWORD),
    )
    PasswordField(
        initial = state.again,
        onValueChange = actions.onAgainChange,
        label = stringResource(R.string.invite_password_again),
        modifier = Modifier.testTag(InviteTags.AGAIN),
    )
    OutlinedTextField(
        value = state.deviceName,
        onValueChange = actions.onDeviceNameChange,
        label = { Text(stringResource(R.string.login_device_name)) },
        supportingText = { Text(stringResource(R.string.login_device_name_hint)) },
        singleLine = true,
        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
        modifier = Modifier.fillMaxWidth(),
    )
    state.problem?.let { Problem(it) }
    Button(
        onClick = actions.onCreate,
        enabled = state.username.isNotBlank() && state.password.isNotEmpty() && !state.creating,
        modifier = Modifier.fillMaxWidth().testTag(InviteTags.CREATE),
    ) {
        Busy(state.creating, R.string.invite_creating, R.string.invite_create)
    }
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.Center) {
        TextButton(onClick = actions.onClose) { Text(stringResource(R.string.invite_cancel)) }
    }
}

@Composable
private fun Busy(
    busy: Boolean,
    busyText: Int,
    idleText: Int,
) {
    if (busy) {
        CircularProgressIndicator(Modifier.height(18.dp), strokeWidth = 2.dp)
        Spacer(Modifier.padding(end = 8.dp))
        Text(stringResource(busyText))
    } else {
        Text(stringResource(idleText))
    }
}

@Composable
private fun Problem(problem: InviteProblem) {
    Text(problemText(problem), color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium)
}

@Composable
private fun problemText(problem: InviteProblem): String =
    when (problem) {
        InviteProblem.BadLink -> {
            stringResource(R.string.invite_error_link)
        }

        InviteProblem.NotValid -> {
            stringResource(R.string.invite_error_not_valid)
        }

        InviteProblem.PasswordsDiffer -> {
            stringResource(R.string.invite_error_passwords_differ)
        }

        InviteProblem.PasswordTooShort -> {
            stringResource(R.string.invite_error_password_short)
        }

        InviteProblem.BadUsername -> {
            stringResource(R.string.invite_error_username)
        }

        InviteProblem.UsernameTaken -> {
            stringResource(R.string.invite_error_username_taken)
        }

        is InviteProblem.TooManyAttempts -> {
            problem.retryAfterSeconds?.let { pluralStringResource(R.plurals.login_error_too_many, it.toInt(), it.toInt()) }
                ?: stringResource(R.string.login_error_too_many_unknown)
        }

        InviteProblem.ServerBusy -> {
            stringResource(R.string.login_error_busy)
        }

        InviteProblem.Offline -> {
            stringResource(R.string.login_error_offline)
        }

        is InviteProblem.Blocked -> {
            stringResource(R.string.login_error_blocked, problem.hostKey)
        }

        InviteProblem.CreatedNotStored -> {
            stringResource(R.string.invite_error_not_stored)
        }

        is InviteProblem.Other -> {
            stringResource(R.string.invite_error_other, serverText(problem.code, problem.message))
        }

        InviteProblem.Unexpected -> {
            stringResource(R.string.login_error_unexpected)
        }
    }
