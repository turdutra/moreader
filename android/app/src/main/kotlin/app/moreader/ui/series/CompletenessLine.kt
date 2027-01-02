package app.moreader.ui.series

import androidx.compose.runtime.Composable
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import app.moreader.R
import app.moreader.data.model.SeriesCompleteness

/** More gaps than this are cut off: it is one line. */
private const val MAX_LISTED = 8

/** "5", "5 and 7–9", "5, 7–9 and 12". */
@Composable
private fun list(items: List<String>): String =
    when {
        items.size > MAX_LISTED -> items.take(MAX_LISTED).joinToString(", ") + ", …"
        items.size < 2 -> items.joinToString()
        else -> stringResource(R.string.completeness_list_last, items.dropLast(1).joinToString(", "), items.last())
    }

/**
 * The line of a series page about what there is of it and what is missing (ADR 0039):
 * "12 of 14 volumes · missing 5 and 7–9 · finished". Null with nothing certain to say.
 */
@Composable
fun completenessLine(completeness: SeriesCompleteness?): String? {
    if (completeness == null) return null
    val counted =
        when (completeness.unit) {
            "volume" -> completeness.totalVolumes
            "chapter" -> completeness.totalChapters
            else -> null
        }
    val volumes = completeness.totalVolumes
    val count = counted ?: volumes ?: completeness.totalChapters
    val parts = mutableListOf<String>()
    if (count != null) {
        val chapters = if (counted != null) completeness.unit == "chapter" else volumes == null
        val unit = if (chapters) R.plurals.completeness_chapters else R.plurals.completeness_volumes
        val total = pluralStringResource(unit, count, count)
        val have = completeness.have?.takeIf { counted != null }
        parts += if (have == null) total else stringResource(R.string.completeness_have, have.toString(), total)
    }
    if (completeness.missing.isNotEmpty()) {
        parts += stringResource(R.string.completeness_missing, list(completeness.missing))
    }
    val status =
        when (completeness.status) {
            "ongoing" -> R.string.completeness_ongoing
            "finished" -> R.string.completeness_finished
            "hiatus" -> R.string.completeness_hiatus
            "cancelled" -> R.string.completeness_cancelled
            else -> null
        }
    if (status != null) parts += stringResource(status)
    return parts.joinToString(" · ").ifEmpty { null }
}
