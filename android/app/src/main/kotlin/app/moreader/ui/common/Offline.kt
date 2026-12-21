package app.moreader.ui.common

import androidx.compose.runtime.Composable
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.compositionLocalOf
import app.moreader.ui.library.OfflineBanner

/** True while the server cannot be reached: the screens show what is stored, with [OfflineLine]. */
val LocalOffline = compositionLocalOf { false }

/** While offline, the books that can still be opened; null when nothing needs marking. */
val LocalOnPhoneOnly = compositionLocalOf<Set<Long>?> { null }

@Composable
@ReadOnlyComposable
fun notOnPhone(workId: Long): Boolean = LocalOnPhoneOnly.current?.let { workId !in it } == true

/** The small "Offline" line, on the screens that show stored data. */
@Composable
fun OfflineLine() {
    if (LocalOffline.current) OfflineBanner()
}
