package app.moreader.ui.clippings

import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.SnackbarResult
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import app.moreader.R
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.collectLatest

const val CLIPPING_SAVED_TAG = "clipping-saved"

/** "Saved to your Journal · View" over whatever screen the clipping was taken on. */
@Composable
fun ClippingSavedHost(
    saved: Flow<String>,
    onView: (String) -> Unit,
    modifier: Modifier = Modifier,
) {
    val host = remember { SnackbarHostState() }
    val text = stringResource(R.string.clipping_saved)
    val view = stringResource(R.string.clipping_view)
    val open by rememberUpdatedState(onView)
    LaunchedEffect(saved) {
        saved.collectLatest { id ->
            val result = host.showSnackbar(text, actionLabel = view, duration = SnackbarDuration.Short)
            if (result == SnackbarResult.ActionPerformed) open(id)
        }
    }
    SnackbarHost(host, modifier.testTag(CLIPPING_SAVED_TAG))
}
