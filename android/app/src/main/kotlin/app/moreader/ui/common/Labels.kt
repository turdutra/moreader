package app.moreader.ui.common

import androidx.compose.runtime.Composable
import androidx.compose.ui.res.stringResource
import app.moreader.R
import app.moreader.data.model.ItemKind
import app.moreader.data.model.ReadStatus
import app.moreader.data.repo.LoadError

@Composable
fun ItemKind.label(): String =
    stringResource(
        when (this) {
            ItemKind.Epub -> R.string.kind_epub
            ItemKind.Pdf -> R.string.kind_pdf
            ItemKind.Audio -> R.string.kind_audio
            ItemKind.Mobi -> R.string.kind_mobi
            ItemKind.Fb2 -> R.string.kind_fb2
            ItemKind.Unknown -> R.string.kind_unknown
        },
    )

@Composable
fun ReadStatus.label(): String =
    stringResource(
        when (this) {
            ReadStatus.Want -> R.string.status_want
            ReadStatus.Reading -> R.string.status_reading
            ReadStatus.Finished -> R.string.status_finished
            ReadStatus.Abandoned -> R.string.status_abandoned
            ReadStatus.Unknown -> R.string.error_unexpected
        },
    )

@Composable
fun LoadError.message(): String =
    when (this) {
        LoadError.Offline -> stringResource(R.string.error_offline)
        is LoadError.CleartextBlocked -> stringResource(R.string.error_blocked, hostKey)
        LoadError.SessionExpired -> stringResource(R.string.error_session_expired)
        is LoadError.Server -> stringResource(R.string.error_server, status)
        LoadError.Unexpected -> stringResource(R.string.error_unexpected)
    }

/** "4.5" for 9 half stars. */
fun ratingText(halfStars: Int): String {
    val clamped = halfStars.coerceIn(0, 10)
    return if (clamped % 2 == 0) (clamped / 2).toString() else "${clamped / 2}.5"
}

/** "★★★★½" for 9 half stars. */
fun ratingStars(halfStars: Int): String {
    val clamped = halfStars.coerceIn(0, 10)
    return "★".repeat(clamped / 2) + if (clamped % 2 == 1) "½" else ""
}

@Composable
fun formatDuration(seconds: Double): String {
    val totalMinutes = (seconds / 60).toLong().coerceAtLeast(0)
    val hours = (totalMinutes / 60).toInt()
    val minutes = (totalMinutes % 60).toInt()
    return if (hours == 0) {
        stringResource(R.string.duration_minutes, minutes)
    } else {
        stringResource(R.string.duration_hours_minutes, hours, minutes)
    }
}
