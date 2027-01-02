package app.moreader.ui.common

import androidx.compose.runtime.Composable
import androidx.compose.ui.res.stringResource
import app.moreader.R
import app.moreader.data.api.serverErrorRes
import app.moreader.data.model.ItemKind
import app.moreader.data.model.ReadStatus
import app.moreader.data.model.ReadingDirection
import app.moreader.data.repo.LoadError
import java.text.DecimalFormatSymbols

@Composable
fun ItemKind.label(): String =
    stringResource(
        when (this) {
            ItemKind.Epub -> R.string.kind_epub
            ItemKind.Pdf -> R.string.kind_pdf
            ItemKind.Audio -> R.string.kind_audio
            ItemKind.Comic -> R.string.kind_comic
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
        LoadError.Offline -> LocalServerProblem.current?.message() ?: stringResource(R.string.error_offline)
        LoadError.NoSpace -> stringResource(R.string.download_error_no_space)
        is LoadError.CleartextBlocked -> stringResource(R.string.error_blocked, hostKey)
        LoadError.SessionExpired -> stringResource(R.string.error_session_expired)
        LoadError.NoFiles -> stringResource(R.string.error_no_files)
        is LoadError.Server -> serverErrorRes(code)?.let { stringResource(it) } ?: stringResource(R.string.error_server, status)
        LoadError.Unexpected -> stringResource(R.string.error_unexpected)
    }

/** Our words for the server's error [code], else its own [message]. */
@Composable
fun serverText(
    code: String?,
    message: String,
): String = serverErrorRes(code)?.let { stringResource(it) } ?: message

/** "4.5" for 9 half stars. */
fun ratingText(halfStars: Int): String {
    val clamped = halfStars.coerceIn(0, 10)
    return if (clamped % 2 == 0) (clamped / 2).toString() else "${clamped / 2}${DecimalFormatSymbols.getInstance().decimalSeparator}5"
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

/** "2" for 2.0, "44.5" for 44.5: volume and chapter numbers as people write them. */
fun formatNumber(value: Double): String = if (value % 1.0 == 0.0) value.toLong().toString() else value.toString()

/** "Vol. 2 Ch. 10", "Vol. 2" or "Ch. 10"; null for a work that is neither a volume nor a chapter. */
@Composable
fun volumeChapterLabel(
    volume: Double?,
    chapter: Double?,
    volumeEnd: Double? = null,
    chapterEnd: Double? = null,
): String? {
    fun range(
        first: Double,
        end: Double?,
    ) = if (end == null) formatNumber(first) else "${formatNumber(first)}–${formatNumber(end)}"
    return when {
        volume != null && chapter != null -> {
            stringResource(R.string.vol_ch, range(volume, volumeEnd), range(chapter, chapterEnd))
        }

        volume != null -> {
            stringResource(R.string.vol, range(volume, volumeEnd))
        }

        chapter != null -> {
            stringResource(R.string.ch, range(chapter, chapterEnd))
        }

        else -> {
            null
        }
    }
}

@Composable
fun ReadingDirection.label(): String =
    stringResource(
        when (this) {
            ReadingDirection.Ltr -> R.string.direction_ltr
            ReadingDirection.Rtl -> R.string.direction_rtl
            ReadingDirection.Webtoon -> R.string.direction_webtoon
            ReadingDirection.Unknown -> R.string.kind_unknown
        },
    )

/** "1:23:45" or "23:45": a position in a book, as a player shows it. */
fun formatClock(seconds: Double): String {
    val total = if (seconds.isFinite()) seconds.toLong().coerceAtLeast(0) else 0L
    val h = total / 3600
    val m = (total % 3600) / 60
    val s = total % 60
    return if (h > 0) "%d:%02d:%02d".format(h, m, s) else "%d:%02d".format(m, s)
}

/** "12.4 MB", "1.2 GB": decimal units like the system's storage screens. */
fun formatBytes(bytes: Long): String {
    if (bytes < 1000) return "$bytes B"
    val units = listOf("kB", "MB", "GB", "TB")
    var value = bytes.toDouble()
    var unit = -1
    while (value >= 1000 && unit < units.lastIndex) {
        value /= 1000
        unit++
    }
    val text = if (value >= 100 || unit == 0) "%.0f".format(value) else "%.1f".format(value)
    return "$text ${units[unit]}"
}
