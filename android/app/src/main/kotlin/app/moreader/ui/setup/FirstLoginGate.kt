package app.moreader.ui.setup

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.moreader.data.account.AccountSettingsRepository
import app.moreader.data.api.AccountSettingsDto
import app.moreader.ui.common.LogoImage
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.withTimeoutOrNull

private const val ASK_TIMEOUT_MS = 5_000L

/** What is cached about the account; null inside means the server was never asked. */
private data class Cached(
    val settings: AccountSettingsDto?,
)

/**
 * Shows [setup] to an account that has not been through it, else [content] (ADR 0025). An account known to be set up
 * goes straight in, offline too; otherwise the server is asked first, for a few seconds at most. It is decided once:
 * after [content] was shown, a "not set up" that arrives later waits for the next start or sign-in. [login] tells one
 * sign-in from the next.
 */
@Composable
fun FirstLoginGate(
    repository: AccountSettingsRepository,
    login: Long,
    setup: @Composable () -> Unit,
    /** Whether the server answers (ADR 0015): while it does not, nobody waits here and no setup appears. */
    online: StateFlow<Boolean>? = null,
    content: @Composable () -> Unit,
) {
    val cached by remember(repository) { repository.settings.map(::Cached) }.collectAsStateWithLifecycle(null)
    // Both kept across the recreation that a change of language causes.
    var asked by rememberSaveable(login) { mutableStateOf(false) }
    var entered by rememberSaveable(login) { mutableStateOf(false) }
    LaunchedEffect(repository, login) {
        withTimeoutOrNull(ASK_TIMEOUT_MS) { repository.refresh() }
        asked = true
    }
    val reachable by remember(online) { online ?: MutableStateFlow(true) }.collectAsStateWithLifecycle()
    var inSetup by rememberSaveable(login) { mutableStateOf(false) }
    // A setup already on screen is not taken away by a request that failed inside it.
    val away = !reachable && !inSetup
    val known = cached
    val done = known?.settings?.setupDone
    when {
        entered || away || done == true || (known != null && asked && done != false) -> {
            SideEffect { entered = true }
            content()
        }

        known == null || !asked -> {
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { LogoImage(Modifier.height(120.dp)) }
        }

        else -> {
            SideEffect { inSetup = true }
            setup()
        }
    }
}
