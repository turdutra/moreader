package app.moreader.ui.library

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyGridState
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.Badge
import androidx.compose.material3.BadgedBox
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedIconButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.paging.LoadState
import androidx.paging.compose.LazyPagingItems
import androidx.paging.compose.itemKey
import app.moreader.R
import app.moreader.data.library.LibraryFilter
import app.moreader.data.library.LibrarySort
import app.moreader.data.library.SortValues
import app.moreader.data.library.asEntry
import app.moreader.data.library.entryOrder
import app.moreader.data.model.ContinueItem
import app.moreader.data.model.ContinueOther
import app.moreader.data.model.ItemKind
import app.moreader.data.model.LibraryCard
import app.moreader.data.model.SeriesEntry
import app.moreader.data.model.WorkSummary
import app.moreader.data.phone.PhoneIds
import app.moreader.data.repo.toLoadError
import app.moreader.ui.FormatIcons
import app.moreader.ui.common.CenteredProgress
import app.moreader.ui.common.CoverAspect
import app.moreader.ui.common.CoverImage
import app.moreader.ui.common.LocalServerProblem
import app.moreader.ui.common.MessageState
import app.moreader.ui.common.cardLabel
import app.moreader.ui.common.formatsLine
import app.moreader.ui.common.message
import app.moreader.ui.common.notOnPhone
import app.moreader.ui.common.volumeChapterLabel
import app.moreader.ui.journal.JournalIcons
import app.moreader.ui.phone.CopyBadge
import app.moreader.ui.phone.PhoneBadge

object LibraryTags {
    const val GRID = "library-grid"
    const val SEARCH = "library-search"
    const val CONTINUE_ROW = "continue-row"

    fun continueItem(itemId: Long) = "continue-$itemId"

    /** The round button of a card, by the item it opens. */
    fun continueOther(itemId: Long) = "continue-other-$itemId"

    const val FILTER = "library-filter"
    const val ON_PHONE_GRID = "library-on-phone-grid"
    const val ADD_BOOKS = "library-add-books"

    fun view(view: LibraryView) = "library-view-${view.name}"

    /** "All books" or "Results", with the Sort button, above the list. */
    const val LIST_HEADING = "library-list-heading"
}

/**
 * The top of the Library tab (ADR 0023): search (its placeholder follows the view) and the ⋮ menu. The Filter button
 * says how many filters are on. With no [views] (shelves, ADR 0036) it is at the end of the search field, nothing is
 * under it and the Sort button is on the list's [LibraryHeading]. An older server still has a row under the field: the
 * Books · Series · Folders switch, Sort and Filter.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun LibraryTop(
    view: LibraryView,
    onViewChange: (LibraryView) -> Unit,
    query: String,
    onQueryChange: (String) -> Unit,
    filterCount: Int,
    onFilter: () -> Unit,
    modifier: Modifier = Modifier,
    /** The views of the switch: without Series where the series are among the books (ADR 0034). */
    views: List<LibraryView> = LibraryView.entries,
    /** The Sort button of the view, in the row under the field; the folders keep their own order. */
    sortButton: @Composable () -> Unit = {},
    /** After the search field: the ⋮ menu. */
    actions: @Composable RowScope.() -> Unit = {},
) {
    val focus = LocalFocusManager.current
    val placeholder =
        stringResource(
            when (view) {
                LibraryView.Books -> R.string.library_search
                LibraryView.Series -> R.string.series_search
                LibraryView.Folders -> R.string.folders_search
            },
        )
    val filterButton: @Composable () -> Unit = {
        IconButton(onClick = onFilter, modifier = Modifier.testTag(LibraryTags.FILTER)) {
            BadgedBox(badge = { if (filterCount > 0) Badge { Text(filterCount.toString()) } }) {
                Icon(JournalIcons.Filter, contentDescription = stringResource(R.string.filter_button))
            }
        }
    }
    Column(modifier.padding(horizontal = 16.dp, vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            OutlinedTextField(
                value = query,
                onValueChange = onQueryChange,
                placeholder = { Text(placeholder, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                leadingIcon = { Icon(Icons.Filled.Search, contentDescription = null) },
                trailingIcon = {
                    Row {
                        if (query.isNotEmpty()) {
                            IconButton(onClick = { onQueryChange("") }) {
                                Icon(Icons.Filled.Close, contentDescription = stringResource(R.string.library_search_clear))
                            }
                        }
                        if (views.isEmpty()) filterButton()
                    }
                },
                singleLine = true,
                shape = RoundedCornerShape(28.dp),
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                keyboardActions = KeyboardActions(onSearch = { focus.clearFocus() }),
                modifier = Modifier.weight(1f).testTag(LibraryTags.SEARCH),
            )
            actions()
        }
        if (views.isNotEmpty()) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                SingleChoiceSegmentedButtonRow(Modifier.weight(1f)) {
                    views.forEachIndexed { index, entry ->
                        SegmentedButton(
                            selected = view == entry,
                            onClick = { onViewChange(entry) },
                            shape = SegmentedButtonDefaults.itemShape(index, views.size),
                            modifier = Modifier.testTag(LibraryTags.view(entry)),
                            icon = {},
                        ) {
                            Text(
                                stringResource(
                                    when (entry) {
                                        LibraryView.Books -> R.string.view_books
                                        LibraryView.Series -> R.string.tab_series
                                        LibraryView.Folders -> R.string.tab_folders
                                    },
                                ),
                                maxLines = 1,
                            )
                        }
                    }
                }
                sortButton()
                filterButton()
            }
        }
    }
}

/**
 * The line above the list where there is no switch (ADR 0036): what is listed, and the order with its menu. It is part
 * of the list and scrolls with it.
 */
@Composable
fun LibraryHeading(
    /** A search or a filter is on: "Results" instead of "All books". */
    filtering: Boolean,
    modifier: Modifier = Modifier,
    sortButton: @Composable () -> Unit,
) {
    Row(modifier.fillMaxWidth().testTag(LibraryTags.LIST_HEADING), verticalAlignment = Alignment.CenterVertically) {
        Text(
            stringResource(if (filtering) R.string.library_results else R.string.library_all_books),
            modifier = Modifier.weight(1f).semantics { heading() },
            style = MaterialTheme.typography.titleMedium,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        sortButton()
    }
}

/** The books of the Library: the Continue row and the grid of works. Stateless. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun <T : LibraryCard> LibraryContent(
    works: LazyPagingItems<T>,
    continueItems: List<ContinueItem>,
    /** A search or a filter is on: the Continue row is left out and an empty grid says so. */
    filtering: Boolean,
    selectedWorkId: Long?,
    onRefresh: () -> Unit,
    onOpenWork: (Long) -> Unit,
    /** A tap in the Continue row: straight to the reader or the player. */
    onContinue: (ContinueItem) -> Unit,
    /** Its round button: the book's other format. */
    onContinueOther: (ContinueItem, ContinueOther) -> Unit,
    modifier: Modifier = Modifier,
    gridState: LazyGridState = rememberLazyGridState(),
    minCellWidth: Int = 128,
    /** Works the user hid: marked in the grid when they are shown. */
    hiddenIds: Set<Long> = emptySet(),
    /** "Retry" after a failure: tries the server at once. */
    onRetry: () -> Unit = {},
    /** Books from the phone (ADR 0024), mixed into the list by title; they show even while the server does not answer. */
    phoneBooks: List<WorkSummary> = emptyList(),
    /** The order of the list, by which the phone books are placed among the server's. */
    sort: LibrarySort = LibrarySort.DEFAULT,
    /** Set while a search finds nothing within a filter: looks everywhere instead. */
    onSearchWithoutFilters: (() -> Unit)? = null,
    /** Selecting many (ADR 0028); null: no selecting. */
    selection: CardSelection? = null,
    /** Books and series are one list (ADR 0034): the phone books are placed as among cards. */
    entries: Boolean = false,
    onOpenSeries: (Long) -> Unit = {},
    /** What a series card says of its books depends on what the list is narrowed by. */
    series: SeriesWords = SeriesWords(),
    /** The line above the books, below the Continue row ([LibraryHeading]); left out where no books are listed. */
    heading: (@Composable () -> Unit)? = null,
) {
    val refresh = works.loadState.refresh
    PullToRefreshBox(
        isRefreshing = refresh is LoadState.Loading && works.itemCount > 0,
        onRefresh = onRefresh,
        modifier = modifier.fillMaxSize(),
    ) {
        when {
            // Local books do not wait for the server (which may be slow, away or erroring).
            works.itemCount == 0 && phoneBooks.isNotEmpty() -> {
                WorkGrid(
                    works,
                    emptyList(),
                    selectedWorkId,
                    onOpenWork,
                    onContinue,
                    onContinueOther,
                    gridState,
                    minCellWidth,
                    hiddenIds,
                    phoneBooks,
                    sort,
                    selection,
                    entries,
                    onOpenSeries,
                    series,
                    heading,
                )
            }

            works.itemCount == 0 && refresh is LoadState.Loading -> {
                CenteredProgress()
            }

            works.itemCount == 0 && refresh is LoadState.Error -> {
                MessageState(
                    title = stringResource(R.string.library_error_title),
                    body = refresh.error.toLoadError().message(),
                    actionLabel = stringResource(R.string.retry),
                    onAction = {
                        onRetry()
                        works.retry()
                    },
                )
            }

            works.itemCount == 0 && !filtering && continueItems.isEmpty() -> {
                MessageState(
                    title = stringResource(R.string.library_empty_title),
                    body = stringResource(R.string.library_empty_body),
                )
            }

            works.itemCount == 0 && filtering -> {
                NothingFound(onSearchWithoutFilters)
            }

            else -> {
                WorkGrid(
                    works,
                    continueItems.takeIf { !filtering }.orEmpty(),
                    selectedWorkId,
                    onOpenWork,
                    onContinue,
                    onContinueOther,
                    gridState,
                    minCellWidth,
                    hiddenIds,
                    phoneBooks,
                    sort,
                    selection,
                    entries,
                    onOpenSeries,
                    series,
                    heading.takeIf { works.itemCount > 0 },
                )
            }
        }
    }
}

/** "Nothing matches", with a way to search everywhere when a filter may be why. */
@Composable
internal fun NothingFound(
    onSearchWithoutFilters: (() -> Unit)?,
    modifier: Modifier = Modifier,
) {
    MessageState(
        title = stringResource(R.string.library_empty_search_title),
        body = stringResource(R.string.library_empty_search_body),
        modifier = modifier,
        actionLabel = onSearchWithoutFilters?.let { stringResource(R.string.library_search_without_filters) },
        onAction = onSearchWithoutFilters,
    )
}

/** "No connection: showing what is stored on this device." */
@Composable
fun OfflineBanner(
    /** Turns "On this phone" on; null offers nothing. */
    onShowOnPhone: (() -> Unit)? = null,
) {
    Surface(color = MaterialTheme.colorScheme.secondaryContainer, modifier = Modifier.fillMaxWidth()) {
        Column(Modifier.padding(horizontal = 16.dp, vertical = 8.dp)) {
            Text(
                LocalServerProblem.current?.message() ?: stringResource(R.string.library_offline),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSecondaryContainer,
            )
            if (onShowOnPhone != null) {
                TextButton(onClick = onShowOnPhone, contentPadding = PaddingValues(0.dp)) {
                    Text(stringResource(R.string.library_offline_show_on_phone))
                }
            }
        }
    }
}

/** Around the cards of a grid. */
internal fun gridPadding(top: Dp) = PaddingValues(start = 16.dp, top = top, end = 16.dp, bottom = 16.dp)

/** The content types of a grid: a card is recycled only for one of its own kind. */
private const val CARD = "book"
private const val SERIES_CARD = "series"

private fun typeOf(card: LibraryCard?) = if (card is SeriesEntry) SERIES_CARD else CARD

@Composable
private fun <T : LibraryCard> WorkGrid(
    works: LazyPagingItems<T>,
    continueItems: List<ContinueItem>,
    selectedWorkId: Long?,
    onOpenWork: (Long) -> Unit,
    onContinue: (ContinueItem) -> Unit,
    onContinueOther: (ContinueItem, ContinueOther) -> Unit,
    gridState: LazyGridState,
    minCellWidth: Int,
    hiddenIds: Set<Long>,
    phoneBooks: List<WorkSummary>,
    sort: LibrarySort,
    selection: CardSelection?,
    cards: Boolean,
    onOpenSeries: (Long) -> Unit,
    words: SeriesWords,
    heading: (@Composable () -> Unit)?,
) {
    // Server pages arrive in the order; the phone books are placed among the ones loaded (see [mixEntries]). The places
    // hold indexes into this snapshot of the list, and the lambdas below read the same snapshot: the live list may be
    // shorter by the time they run (a refresh), and is only asked for an item that is still in it.
    val snapshot = works.itemSnapshotList
    val complete = snapshot.isEmpty() || works.loadState.append.endOfPaginationReached
    // Kept between recompositions (a selection, a hidden book, leaving the top): it goes through the whole list.
    val entries =
        remember(snapshot, phoneBooks, sort, complete, cards) {
            if (phoneBooks.isEmpty()) {
                null
            } else if (cards) {
                // A series whose values the phone does not know yet takes no part in placing its books.
                val keys =
                    (0 until snapshot.size).map {
                        val card = snapshot[it]
                        if (card is SeriesEntry) card.sorting else card?.sorting?.asEntry()
                    }
                mixEntries(keys, phoneBooks, sort, complete, entryOrder(sort))
            } else {
                mixEntries((0 until snapshot.size).map { snapshot[it]?.sorting ?: SortValues(0, "") }, phoneBooks, sort, complete)
            }
        }
    // Books that land above the first one on screen move it down: Compose keeps following that item. A list that was at
    // its top stays there.
    val atTop by remember(
        gridState,
    ) { derivedStateOf { gridState.firstVisibleItemIndex == 0 && gridState.firstVisibleItemScrollOffset == 0 } }
    val wasAtTop = atTop
    val places = remember(entries, snapshot) { entries?.map { it.phone?.id ?: snapshot.getOrNull(it.index)?.cardKey } }
    // The same for the Continue row when it arrives after the heading: the grid would keep the heading at the top.
    val continuing = continueItems.isNotEmpty()
    LaunchedEffect(places, continuing) { if (wasAtTop) gridState.requestScrollToItem(0) }
    LazyVerticalGrid(
        columns = GridCells.Adaptive(minCellWidth.dp),
        state = gridState,
        // The heading has room of its own above its words: at the top of the list it needs no padding besides.
        contentPadding = gridPadding(top = if (heading != null && continueItems.isEmpty()) 0.dp else 16.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
        modifier = Modifier.fillMaxSize().testTag(LibraryTags.GRID),
    ) {
        if (continueItems.isNotEmpty()) {
            item(span = { GridItemSpan(maxLineSpan) }, key = "continue", contentType = "continue") {
                // While selecting, a tap here selects too.
                val choosing = selection?.active == true
                ContinueRow(
                    continueItems,
                    onTap = { if (choosing) selection.onToggle(it.workId) else onContinue(it) },
                    onOther = onContinueOther.takeUnless { choosing },
                )
            }
        }
        if (heading != null) {
            item(span = { GridItemSpan(maxLineSpan) }, key = "heading", contentType = "heading") { heading() }
        }
        val card: @Composable (LibraryCard) -> Unit = { item ->
            when (item) {
                is WorkSummary -> {
                    WorkCard(
                        item,
                        selected = item.id == selectedWorkId,
                        hidden = item.id in hiddenIds,
                        onClick = { onOpenWork(item.id) },
                        selection = selection,
                    )
                }

                is SeriesEntry -> {
                    SeriesCard(item, words, onClick = { onOpenSeries(item.id) }, selection = selection)
                }
            }
        }
        if (entries == null) {
            items(
                count = works.itemCount,
                key = works.itemKey { it.cardKey },
                contentType = { typeOf(if (it < works.itemCount) works.peek(it) else null) },
            ) { index -> works[index]?.let { card(it) } }
        } else {
            items(
                count = entries.size,
                key = { position ->
                    val e = entries[position]
                    e.phone?.id ?: snapshot.getOrNull(e.index)?.cardKey ?: (Long.MIN_VALUE + e.index)
                },
                contentType = { position ->
                    val e = entries[position]
                    typeOf(e.phone ?: snapshot.getOrNull(e.index))
                },
            ) { position ->
                val entry = entries[position]
                // Only asked for (which loads more pages near it) while it is still in the live list.
                val item = entry.phone ?: if (entry.index < works.itemCount) works[entry.index] else snapshot.getOrNull(entry.index)
                if (item != null) card(item)
            }
        }
        if (works.loadState.append is LoadState.Error) {
            item(span = { GridItemSpan(maxLineSpan) }, key = "append-error") {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Text(stringResource(R.string.library_load_more_failed), Modifier.weight(1f))
                    TextButton(onClick = { works.retry() }) { Text(stringResource(R.string.retry)) }
                }
            }
        }
    }
}

@Composable
private fun ContinueRow(
    items: List<ContinueItem>,
    onTap: (ContinueItem) -> Unit,
    /** The book's other format; null while books are being selected. */
    onOther: ((ContinueItem, ContinueOther) -> Unit)?,
) {
    Column(Modifier.testTag(LibraryTags.CONTINUE_ROW), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(stringResource(R.string.continue_title), style = MaterialTheme.typography.titleMedium)
        val row = rememberLazyListState()
        // A row keeps the book it shows in its place: the one that was just read would come in to the left of the screen.
        val newest = items.firstOrNull()?.itemId
        var shownFirst by rememberSaveable { mutableStateOf(newest) }
        LaunchedEffect(newest) {
            if (newest != shownFirst) row.scrollToItem(0)
            shownFirst = newest
        }
        LazyRow(state = row, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            items(items, key = { it.itemId }) { entry ->
                Column(
                    Modifier
                        .width(112.dp)
                        .clip(RoundedCornerShape(8.dp))
                        .clickable { onTap(entry) }
                        .testTag(LibraryTags.continueItem(entry.itemId))
                        .alpha(if (notOnPhone(entry.workId)) 0.4f else 1f),
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    Box {
                        CoverImage(entry.coverUrl, entry.title, Modifier.fillMaxWidth().aspectRatio(CoverAspect))
                        CopyBadge(entry.workId, Modifier.align(Alignment.TopEnd).padding(4.dp))
                        if (!entry.next) {
                            androidx.compose.material3.LinearProgressIndicator(
                                progress = { (entry.percent / 100.0).toFloat().coerceIn(0f, 1f) },
                                modifier = Modifier.align(Alignment.BottomCenter).fillMaxWidth().padding(6.dp),
                            )
                        }
                        val other = entry.other
                        if (other != null && onOther != null) {
                            OtherFormatButton(entry, other, Modifier.align(Alignment.BottomEnd)) { onOther(entry, other) }
                        }
                    }
                    Text(
                        entry.title,
                        style = MaterialTheme.typography.bodySmall,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Text(
                        if (entry.next) {
                            stringResource(R.string.continue_next)
                        } else {
                            "${entry.kind.cardLabel()} · " + stringResource(R.string.continue_item_percent, entry.percent.toInt())
                        },
                        style = MaterialTheme.typography.labelSmall,
                        color = if (entry.next) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
        }
    }
}

/** The ebook of a book that is listened to, or the audiobook of one that is read: one tap as well (ADR 0023). */
@Composable
private fun OtherFormatButton(
    entry: ContinueItem,
    other: ContinueOther,
    modifier: Modifier,
    onClick: () -> Unit,
) {
    val audio = other.kind == ItemKind.Audio
    val spoken = stringResource(if (audio) R.string.continue_listen_to else R.string.continue_read_on, entry.title)
    OutlinedIconButton(
        onClick = onClick,
        colors =
            IconButtonDefaults.outlinedIconButtonColors(
                containerColor = MaterialTheme.colorScheme.background,
                contentColor = MaterialTheme.colorScheme.primary,
            ),
        // Covers are of any colour.
        border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant),
        // Above the line that says how far the book is.
        modifier = modifier.padding(end = 4.dp, bottom = 14.dp).size(48.dp).testTag(LibraryTags.continueOther(other.itemId)),
    ) {
        Icon(if (audio) FormatIcons.Headphones else FormatIcons.Book, contentDescription = spoken, modifier = Modifier.size(28.dp))
    }
}

@Composable
internal fun WorkCard(
    work: WorkSummary,
    selected: Boolean,
    hidden: Boolean,
    onClick: () -> Unit,
    selection: CardSelection? = null,
) {
    val away = notOnPhone(work.id)
    val container = if (selected) MaterialTheme.colorScheme.primaryContainer else MaterialTheme.colorScheme.background
    Column(
        Modifier
            .clip(RoundedCornerShape(8.dp))
            .selectableCard(work.id, selection, onClick)
            .background(container)
            .padding(4.dp)
            .alpha(
                if (away) {
                    0.4f
                } else if (hidden) {
                    0.55f
                } else {
                    1f
                },
            ).testTag("work-${work.id}"),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Box {
            CoverImage(work.coverUrl, work.title, Modifier.fillMaxWidth().aspectRatio(CoverAspect))
            SelectionMark(work.id, selection, Modifier.align(Alignment.TopStart))
            if (PhoneIds.isPhone(work.id)) PhoneBadge(Modifier.align(Alignment.TopEnd).padding(4.dp))
            CopyBadge(work.id, Modifier.align(Alignment.TopEnd).padding(4.dp))
        }
        Text(work.title, style = MaterialTheme.typography.bodyMedium, maxLines = 2, overflow = TextOverflow.Ellipsis)
        volumeChapterLabel(work.volumeNumber, work.chapterNumber)?.let {
            Text(
                it,
                style = MaterialTheme.typography.labelMedium,
                color = MaterialTheme.colorScheme.onSurface,
                modifier = Modifier.testTag("work-${work.id}-volume"),
            )
        }
        if (work.authorsLine.isNotEmpty()) {
            Text(
                work.authorsLine,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        Text(
            formatsLine(work.kinds) +
                (if (work.missing) " · " + stringResource(R.string.work_missing) else "") +
                (if (hidden) " · " + stringResource(R.string.work_hidden) else "") +
                (if (away) " · " + stringResource(R.string.not_on_phone) else ""),
            style = MaterialTheme.typography.labelSmall,
            color = if (work.missing) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.primary,
            maxLines = if (away) 2 else 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

/** One place of the mixed grid: a phone book, or the loaded server work at [index]. */
internal data class MixEntry(
    val index: Int,
    val phone: WorkSummary? = null,
)

/**
 * Where the phone books go among the server's (ADR 0024): the server's pages come in the Library's order, so each phone
 * book stands before the first loaded server book that sorts after it. Phone books that sort after everything loaded so
 * far wait until the list has been read to its end, so scrolling down reaches them in their place; with no server book
 * loaded at all (still loading, or the server away) they all show.
 *
 * @param server what the loaded server books are sorted by, in the server's order
 * @param phoneBooks in [sort]'s order
 */
internal fun mixEntries(
    server: List<SortValues?>,
    phoneBooks: List<WorkSummary>,
    sort: LibrarySort,
    complete: Boolean,
    /** [entryOrder] where series cards are among the books. */
    order: Comparator<SortValues> = sort.comparator,
): List<MixEntry> {
    val entries = mutableListOf<MixEntry>()
    var next = 0
    for ((index, key) in server.withIndex()) {
        while (key != null && next < phoneBooks.size && order.compare(phoneBooks[next].sorting, key) < 0) {
            entries += MixEntry(-1, phoneBooks[next++])
        }
        entries += MixEntry(index)
    }
    if (complete) while (next < phoneBooks.size) entries += MixEntry(-1, phoneBooks[next++])
    return entries
}
