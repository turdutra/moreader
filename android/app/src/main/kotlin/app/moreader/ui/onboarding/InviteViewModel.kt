package app.moreader.ui.onboarding

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.moreader.data.api.ApiException
import app.moreader.data.api.BadResponseException
import app.moreader.data.api.ServerInfoDto
import app.moreader.data.net.InviteLink
import app.moreader.data.repo.AccountCreatedException
import app.moreader.data.repo.LoadError
import app.moreader.data.repo.SessionManager
import app.moreader.data.repo.toLoadError
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import okhttp3.HttpUrl

/** Why an invite link cannot be followed, or the account not be made. */
sealed interface InviteProblem {
    /** What was pasted is not an invite link. */
    data object BadLink : InviteProblem

    /** Unknown, used, expired or revoked: the server does not say which. */
    data object NotValid : InviteProblem

    data object PasswordsDiffer : InviteProblem

    data object PasswordTooShort : InviteProblem

    data object BadUsername : InviteProblem

    data object UsernameTaken : InviteProblem

    data class TooManyAttempts(
        val retryAfterSeconds: Long?,
    ) : InviteProblem

    data object ServerBusy : InviteProblem

    data object Offline : InviteProblem

    data class Blocked(
        val hostKey: String,
    ) : InviteProblem

    /** The account exists; only this device could not keep the session. */
    data object CreatedNotStored : InviteProblem

    data class Other(
        val message: String,
        val code: String? = null,
    ) : InviteProblem

    data object Unexpected : InviteProblem
}

/** A link whose server answered and whose code can be used. */
data class OpenInvite(
    val link: InviteLink,
    val info: ServerInfoDto,
)

data class InviteState(
    val linkInput: String = "",
    val checking: Boolean = false,
    /** The link points at an http:// server that is not confirmed yet: ask first. */
    val confirmCleartextFor: HttpUrl? = null,
    /** Set once the invite is checked: the account form. */
    val invite: OpenInvite? = null,
    val username: String = "",
    val password: String = "",
    val again: String = "",
    val deviceName: String = "",
    val creating: Boolean = false,
    val problem: InviteProblem? = null,
)

/**
 * The invite flow of onboarding (ADR 0021). Nothing is sent before the user presses a button, also
 * when the link came from another app: it only fills the field.
 */
class InviteViewModel(
    private val sessions: SessionManager,
    defaultDeviceName: String,
    initialLink: String = "",
) : ViewModel() {
    private val _state = MutableStateFlow(InviteState(linkInput = initialLink, deviceName = defaultDeviceName))
    val state: StateFlow<InviteState> = _state

    fun onLinkChange(value: String) =
        _state.update { it.copy(linkInput = value, problem = null, confirmCleartextFor = null) }

    fun onUsernameChange(value: String) = _state.update { it.copy(username = value, problem = null) }

    fun onPasswordChange(value: String) = _state.update { it.copy(password = value, problem = null) }

    fun onAgainChange(value: String) = _state.update { it.copy(again = value, problem = null) }

    fun onDeviceNameChange(value: String) = _state.update { it.copy(deviceName = value) }

    fun check() {
        val s = _state.value
        if (s.checking) return
        val link = InviteLink.parse(s.linkInput)
        if (link == null) {
            _state.update { it.copy(problem = InviteProblem.BadLink) }
        } else if (!sessions.isCleartextConfirmed(link.server)) {
            _state.update { it.copy(confirmCleartextFor = link.server, problem = null) }
        } else {
            verify(link)
        }
    }

    fun confirmCleartext() {
        if (_state.value.confirmCleartextFor == null) return
        val link = InviteLink.parse(_state.value.linkInput) ?: return
        _state.update { it.copy(confirmCleartextFor = null) }
        verify(link)
    }

    fun dismissCleartext() = _state.update { it.copy(confirmCleartextFor = null) }

    /** From the account form back to the link. */
    fun backToLink() = _state.update { it.copy(invite = null, problem = null, password = "", again = "") }

    private fun verify(link: InviteLink) {
        _state.update { it.copy(checking = true, problem = null) }
        viewModelScope.launch {
            try {
                val info = sessions.checkServer(link.server, cleartextConfirmed = true)
                sessions.checkInvite(link.server, link.code)
                _state.update { it.copy(checking = false, invite = OpenInvite(link, info)) }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                _state.update { it.copy(checking = false, problem = problemOf(e)) }
            }
        }
    }

    fun create() {
        val s = _state.value
        val invite = s.invite ?: return
        if (s.creating || s.username.isBlank() || s.password.isEmpty()) return
        val wrong =
            when {
                s.password.length < MIN_PASSWORD -> InviteProblem.PasswordTooShort
                s.password != s.again -> InviteProblem.PasswordsDiffer
                else -> null
            }
        if (wrong != null) {
            _state.update { it.copy(problem = wrong) }
            return
        }
        _state.update { it.copy(creating = true, problem = null) }
        viewModelScope.launch {
            try {
                // The session state flips to SignedIn and this screen goes away.
                sessions.redeemInvite(
                    invite.link.server,
                    invite.info,
                    invite.link.code,
                    s.username.trim(),
                    s.password,
                    s.deviceName.trim(),
                )
                _state.update { it.copy(creating = false, password = "", again = "") }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                val problem = problemOf(e)
                // A dead or used-up invite has no form to fill in any more.
                val over = problem == InviteProblem.NotValid || problem == InviteProblem.CreatedNotStored
                _state.update {
                    it.copy(
                        creating = false,
                        problem = problem,
                        invite = if (over) null else it.invite,
                        password = if (over) "" else it.password,
                        again = if (over) "" else it.again,
                    )
                }
            }
        }
    }

    private fun problemOf(e: Exception): InviteProblem =
        when (e) {
            is AccountCreatedException -> {
                InviteProblem.CreatedNotStored
            }

            is ApiException -> {
                when {
                    e.status == 404 -> InviteProblem.NotValid
                    e.code == "username_taken" -> InviteProblem.UsernameTaken
                    e.code == "invalid_username" -> InviteProblem.BadUsername
                    e.status == 429 -> InviteProblem.TooManyAttempts(e.retryAfterSeconds)
                    e.status == 503 -> InviteProblem.ServerBusy
                    else -> InviteProblem.Other(e.message.orEmpty(), e.code)
                }
            }

            is BadResponseException -> {
                InviteProblem.Unexpected
            }

            else -> {
                when (val error = e.toLoadError()) {
                    LoadError.Offline -> InviteProblem.Offline
                    is LoadError.CleartextBlocked -> InviteProblem.Blocked(error.hostKey)
                    else -> InviteProblem.Unexpected
                }
            }
        }

    private companion object {
        /** What the server asks of a new password. */
        const val MIN_PASSWORD = 8
    }
}
