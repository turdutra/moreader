package app.moreader.ui.onboarding

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.moreader.data.api.ApiException
import app.moreader.data.api.BadResponseException
import app.moreader.data.api.ServerInfoDto
import app.moreader.data.net.ServerUrl
import app.moreader.data.net.ServerUrlResult
import app.moreader.data.repo.LoadError
import app.moreader.data.repo.SessionManager
import app.moreader.data.repo.toLoadError
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import okhttp3.HttpUrl
import java.security.GeneralSecurityException

enum class OnboardingStep { Server, Login }

sealed interface UrlProblem {
    data class Invalid(
        val reason: ServerUrlResult.Reason,
    ) : UrlProblem

    data class Unreachable(
        val address: String,
        val error: LoadError,
    ) : UrlProblem

    data class NotMoreader(
        val address: String,
    ) : UrlProblem
}

sealed interface LoginProblem {
    data object WrongCredentials : LoginProblem

    data class TooManyAttempts(
        val retryAfterSeconds: Long?,
    ) : LoginProblem

    data object ServerBusy : LoginProblem

    data object Offline : LoginProblem

    data class Blocked(
        val hostKey: String,
    ) : LoginProblem

    data object StorageFailed : LoginProblem

    data class Other(
        val message: String,
        val code: String? = null,
    ) : LoginProblem

    data object Unexpected : LoginProblem
}

/** A server that answered `GET /info`. */
data class VerifiedServer(
    val url: HttpUrl,
    val info: ServerInfoDto,
) {
    val cleartext get() = !url.isHttps
}

data class OnboardingState(
    val step: OnboardingStep = OnboardingStep.Server,
    val urlInput: String = "",
    val checking: Boolean = false,
    val urlProblem: UrlProblem? = null,
    /** The user typed an http:// address that is not confirmed yet: ask first. */
    val confirmCleartextFor: HttpUrl? = null,
    val server: VerifiedServer? = null,
    val username: String = "",
    val password: String = "",
    val deviceName: String = "",
    val loggingIn: Boolean = false,
    val loginProblem: LoginProblem? = null,
    /** The previous session was ended by the server, not by the user. */
    val sessionEnded: Boolean = false,
    /** The user signed out offline: the server may still hold the token. */
    val serverNotNotified: Boolean = false,
)

class OnboardingViewModel(
    private val sessions: SessionManager,
    defaultDeviceName: String,
    lastServerUrl: String?,
    sessionEnded: Boolean,
    serverNotNotified: Boolean = false,
) : ViewModel() {
    private val _state =
        MutableStateFlow(
            OnboardingState(
                urlInput = lastServerUrl?.trimEnd('/').orEmpty(),
                deviceName = defaultDeviceName,
                sessionEnded = sessionEnded,
                serverNotNotified = serverNotNotified,
            ),
        )
    val state: StateFlow<OnboardingState> = _state

    fun onUrlChange(value: String) =
        _state.update {
            it.copy(urlInput = value, urlProblem = null, server = null, confirmCleartextFor = null)
        }

    /** "Check server": validates the text, asks for confirmation for http://, then calls `GET /info`. */
    fun checkServer() {
        if (_state.value.checking) return
        when (val parsed = ServerUrl.parse(_state.value.urlInput)) {
            is ServerUrlResult.Invalid -> {
                _state.update { it.copy(urlProblem = UrlProblem.Invalid(parsed.reason)) }
            }

            is ServerUrlResult.Valid -> {
                if (parsed.cleartext && !sessions.isCleartextConfirmed(parsed.url)) {
                    _state.update { it.copy(confirmCleartextFor = parsed.url, urlProblem = null) }
                } else {
                    verify(parsed.url, confirmed = true)
                }
            }
        }
    }

    fun confirmCleartext() {
        val url = _state.value.confirmCleartextFor ?: return
        _state.update { it.copy(confirmCleartextFor = null) }
        verify(url, confirmed = true)
    }

    fun dismissCleartext() = _state.update { it.copy(confirmCleartextFor = null) }

    private fun verify(
        url: HttpUrl,
        confirmed: Boolean,
    ) {
        _state.update { it.copy(checking = true, urlProblem = null, server = null) }
        viewModelScope.launch {
            val address = ServerUrl.display(url)
            val result =
                try {
                    val info = sessions.checkServer(url, confirmed)
                    _state.update { it.copy(checking = false, server = VerifiedServer(url, info)) }
                    return@launch
                } catch (e: CancellationException) {
                    throw e
                } catch (e: BadResponseException) {
                    UrlProblem.NotMoreader(address)
                } catch (e: ApiException) {
                    if (e.status == 404) UrlProblem.NotMoreader(address) else UrlProblem.Unreachable(address, e.toLoadError())
                } catch (e: Exception) {
                    UrlProblem.Unreachable(address, e.toLoadError())
                }
            _state.update { it.copy(checking = false, urlProblem = result) }
        }
    }

    /** Server verified (and set up): on to the login form. */
    fun continueToLogin() {
        val server = _state.value.server ?: return
        if (server.info.setupRequired) return
        _state.update { it.copy(step = OnboardingStep.Login, loginProblem = null) }
    }

    fun backToServer() = _state.update { it.copy(step = OnboardingStep.Server, loginProblem = null, password = "") }

    fun onUsernameChange(value: String) = _state.update { it.copy(username = value, loginProblem = null) }

    fun onPasswordChange(value: String) = _state.update { it.copy(password = value, loginProblem = null) }

    fun onDeviceNameChange(value: String) = _state.update { it.copy(deviceName = value) }

    val canSubmit: Boolean
        get() = _state.value.run { username.isNotBlank() && password.isNotEmpty() && !loggingIn }

    fun login() {
        val s = _state.value
        val server = s.server ?: return
        if (!canSubmit) return
        _state.update { it.copy(loggingIn = true, loginProblem = null) }
        viewModelScope.launch {
            val problem =
                try {
                    sessions.login(server.url, server.info, s.username.trim(), s.password, s.deviceName.trim())
                    null // the session state flips to SignedIn and this screen goes away
                } catch (e: CancellationException) {
                    throw e
                } catch (e: ApiException) {
                    when {
                        e.code == "invalid_credentials" -> LoginProblem.WrongCredentials
                        e.status == 429 || e.code == "too_many_attempts" -> LoginProblem.TooManyAttempts(e.retryAfterSeconds)
                        e.status == 503 || e.code == "server_busy" -> LoginProblem.ServerBusy
                        else -> LoginProblem.Other(e.message.orEmpty(), e.code)
                    }
                } catch (e: BadResponseException) {
                    LoginProblem.Unexpected
                } catch (e: GeneralSecurityException) {
                    LoginProblem.StorageFailed
                } catch (e: Exception) {
                    when (val error = e.toLoadError()) {
                        LoadError.Offline -> LoginProblem.Offline
                        is LoadError.CleartextBlocked -> LoginProblem.Blocked(error.hostKey)
                        else -> LoginProblem.Unexpected
                    }
                }
            _state.update {
                it.copy(loggingIn = false, loginProblem = problem, password = if (problem == null) "" else it.password)
            }
        }
    }
}
