package app.moreader.ui.library

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.data.library.LibraryFilter
import app.moreader.data.model.ItemKind
import app.moreader.data.model.SeriesEntry
import app.moreader.ui.common.CoverAspect
import app.moreader.ui.common.CoverImage
import app.moreader.ui.common.label
import app.moreader.ui.common.seriesNotOnPhone
import app.moreader.ui.series.SeriesTags

/** What the list is narrowed by, which a series card's count speaks of. */
data class SeriesWords(
    val filter: LibraryFilter = LibraryFilter.NONE,
    val searching: Boolean = false,
)

/**
 * A series among the books (ADR 0034): a book card with two more covers peeking out behind its cover, up and to the
 * right, into the gap between cards. A tap opens the series page.
 */
@Composable
internal fun SeriesCard(
    series: SeriesEntry,
    words: SeriesWords,
    onClick: () -> Unit,
    selection: CardSelection? = null,
) {
    val away = seriesNotOnPhone(series.id)
    val shape = RoundedCornerShape(8.dp)
    val selected = selection?.active == true && selection.series[series.id]?.all { it in selection.ids } == true
    val container = if (selected) MaterialTheme.colorScheme.primaryContainer else MaterialTheme.colorScheme.background
    Column(
        Modifier
            .selectableSeries(series.id, selection, onClick)
            .background(container, shape)
            .padding(4.dp)
            // Unlike Modifier.alpha, this does not cut off what peeks out of the card.
            .graphicsLayer { alpha = if (away) 0.4f else 1f }
            .testTag(SeriesTags.card(series.id)),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Box {
            Sheet(8.dp, MaterialTheme.colorScheme.surfaceVariant, Modifier.matchParentSize())
            Sheet(4.dp, MaterialTheme.colorScheme.surfaceContainerHigh, Modifier.matchParentSize())
            CoverImage(series.coverUrl, series.name, Modifier.fillMaxWidth().aspectRatio(CoverAspect))
            SeriesSelectionMark(series.id, selection, Modifier.align(Alignment.TopStart))
        }
        Text(series.name, style = MaterialTheme.typography.bodyMedium, maxLines = 2, overflow = TextOverflow.Ellipsis)
        val count = countLine(series, words)
        val spoken = stringResource(R.string.series_card_description, count)
        Text(
            count,
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.semantics { contentDescription = spoken }.testTag("series-${series.id}-count"),
        )
        val kinds = series.kinds.map { it.label() }.joinToString(" · ")
        val missing = if (away) stringResource(R.string.not_on_phone) else ""
        val formats = listOf(kinds, missing).filter { it.isNotEmpty() }.joinToString(" · ")
        if (formats.isNotEmpty()) {
            Text(
                formats,
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.primary,
                maxLines = if (away) 2 else 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

/** One of the covers behind. */
@Composable
private fun Sheet(
    by: androidx.compose.ui.unit.Dp,
    color: androidx.compose.ui.graphics.Color,
    modifier: Modifier,
) {
    val shape = RoundedCornerShape(8.dp)
    Box(modifier.offset(x = by, y = -by).background(color, shape).border(1.dp, MaterialTheme.colorScheme.outlineVariant, shape))
}

/** "12 books · 3 read", or how many of them match while a search or a filter is on (as the web client says it). */
@Composable
private fun countLine(
    series: SeriesEntry,
    words: SeriesWords,
): String {
    val filter = words.filter
    val matching = series.matchingCount
    val total = series.workCount
    if (filter.narrows) {
        // Words for a format filter alone.
        val formats = filter.formats.takeIf { it.isNotEmpty() && filter.copy(showHidden = false).count == it.size }
        val text =
            when {
                formats == null -> R.string.series_match
                formats.all { it == ItemKind.Audio } -> R.string.series_match_audio
                formats.all { it == ItemKind.Comic } -> R.string.series_match_comic
                formats.none { it == ItemKind.Audio || it == ItemKind.Comic } -> R.string.series_match_ebook
                else -> R.string.series_match
            }
        return stringResource(text, matching, total)
    }
    if (words.searching && matching < total) return stringResource(R.string.series_match, matching, total)
    val books = pluralStringResource(R.plurals.series_books, total, total)
    if (series.finishedCount == 0) return books
    return books + " · " + pluralStringResource(R.plurals.series_books_read, series.finishedCount, series.finishedCount)
}
