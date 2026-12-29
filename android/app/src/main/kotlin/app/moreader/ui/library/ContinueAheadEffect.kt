package app.moreader.ui.library

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.repeatOnLifecycle
import app.moreader.ahead.ContinueAhead
import app.moreader.feature.comic.ComicWindow

/**
 * Makes the first books of the Continue row ready (ADR 0035) while the Library is [shown] and the app is in front. A tap on a
 * book ends it: the Library is left, or another book is selected beside it.
 */
@Composable
fun ContinueAheadEffect(
    ahead: ContinueAhead?,
    shown: Boolean,
    library: LibraryViewModel,
) {
    if (ahead == null || !shown) return
    val selected by library.selectedWork.collectAsStateWithLifecycle()
    val window = LocalWindowInfo.current.containerSize
    val density = LocalDensity.current.density
    val owner = LocalLifecycleOwner.current
    LaunchedEffect(ahead, library, selected, window, density, owner) {
        if (window.width <= 0 || window.height <= 0) return@LaunchedEffect
        owner.lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            ahead.run(library.continueItems, ComicWindow(window.width / density, window.height / density, density), library.repository)
        }
    }
}
