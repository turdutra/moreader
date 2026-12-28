package app.moreader.ui.common

import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.collectLatest

/** A line said over whatever screen is open, for what outlives the screen that did it. */
@Composable
fun NoticeHost(
    notices: Flow<String>,
    modifier: Modifier = Modifier,
) {
    val host = remember { SnackbarHostState() }
    LaunchedEffect(notices) { notices.collectLatest { host.showSnackbar(it) } }
    SnackbarHost(host, modifier)
}
