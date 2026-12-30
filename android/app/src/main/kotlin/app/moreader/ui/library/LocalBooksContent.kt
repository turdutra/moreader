package app.moreader.ui.library

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyGridState
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.data.model.LibraryCard
import app.moreader.data.model.SeriesEntry
import app.moreader.data.model.WorkSummary
import app.moreader.ui.common.MessageState

/**
 * "On this phone": the books that are here, whatever the server does. A plain list in memory (from Room), no paging and
 * nothing to wait for.
 */
@Composable
fun LocalBooksContent(
    books: List<LibraryCard>,
    /** A search or a filter is on: an empty list says nothing matches. */
    filtering: Boolean,
    selectedWorkId: Long?,
    onOpenWork: (Long) -> Unit,
    modifier: Modifier = Modifier,
    gridState: LazyGridState = rememberLazyGridState(),
    minCellWidth: Int = 128,
    hiddenIds: Set<Long> = emptySet(),
    onSearchWithoutFilters: (() -> Unit)? = null,
    selection: CardSelection? = null,
    onOpenSeries: (Long) -> Unit = {},
    series: SeriesWords = SeriesWords(),
    heading: (@Composable () -> Unit)? = null,
) {
    if (books.isEmpty()) {
        if (filtering) {
            NothingFound(onSearchWithoutFilters, modifier)
        } else {
            MessageState(
                title = stringResource(R.string.phone_empty_title),
                body = stringResource(R.string.phone_empty_body),
                modifier = modifier,
            )
        }
        return
    }
    LazyVerticalGrid(
        columns = GridCells.Adaptive(minCellWidth.dp),
        state = gridState,
        contentPadding = gridPadding(top = if (heading != null) 0.dp else 16.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
        modifier = modifier.fillMaxSize().testTag(LibraryTags.ON_PHONE_GRID),
    ) {
        if (heading != null) {
            item(span = { GridItemSpan(maxLineSpan) }, key = "heading", contentType = "heading") { heading() }
        }
        items(books, key = { it.cardKey }, contentType = { if (it is SeriesEntry) "series" else "book" }) { card ->
            when (card) {
                is WorkSummary -> {
                    WorkCard(
                        card,
                        selected = card.id == selectedWorkId,
                        hidden = card.id in hiddenIds,
                        onClick = { onOpenWork(card.id) },
                        selection = selection,
                    )
                }

                is SeriesEntry -> {
                    SeriesCard(card, series, onClick = { onOpenSeries(card.id) }, selection = selection)
                }
            }
        }
    }
}
