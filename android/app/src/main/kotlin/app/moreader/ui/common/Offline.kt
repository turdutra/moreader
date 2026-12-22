package app.moreader.ui.common

import androidx.compose.runtime.Composable
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.ui.res.stringResource
import app.moreader.R
import app.moreader.data.net.ServerProblem
import app.moreader.ui.library.OfflineBanner

/** True while the server cannot be reached: the screens show what is stored, with [OfflineLine]. */
val LocalOffline = compositionLocalOf { false }

/** Why the server is unreachable, when that has its own words. */
val LocalServerProblem = compositionLocalOf<ServerProblem?> { null }

@Composable
fun ServerProblem.message(): String =
    stringResource(
        when (this) {
            ServerProblem.Certificate -> R.string.server_certificate_untrusted
            ServerProblem.UnknownHost -> R.string.server_address_not_found
        },
    )

/** While offline, the books that can still be opened; null when nothing needs marking. */
val LocalOnPhoneOnly = compositionLocalOf<Set<Long>?> { null }

/** While offline, the series with at least one book that can still be opened; null when nothing needs marking. */
val LocalSeriesOnPhoneOnly = compositionLocalOf<Set<Long>?> { null }

@Composable
@ReadOnlyComposable
fun seriesNotOnPhone(seriesId: Long): Boolean = LocalSeriesOnPhoneOnly.current?.let { seriesId !in it } == true

@Composable
@ReadOnlyComposable
fun notOnPhone(workId: Long): Boolean = missingHere(LocalOnPhoneOnly.current, workId)

/** A book from the phone (ADR 0024, a negative id) is always here. */
fun missingHere(
    onPhone: Set<Long>?,
    workId: Long,
): Boolean = workId > 0 && onPhone != null && workId !in onPhone

/** The small "Offline" line, on the screens that show stored data. */
@Composable
fun OfflineLine() {
    if (LocalOffline.current) OfflineBanner()
}
