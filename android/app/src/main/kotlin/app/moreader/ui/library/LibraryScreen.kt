package app.moreader.ui.library

import androidx.compose.animation.AnimatedVisibility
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
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyGridState
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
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
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.paging.LoadState
import androidx.paging.compose.LazyPagingItems
import androidx.paging.compose.itemKey
import app.moreader.R
import app.moreader.data.model.ContinueItem
import app.moreader.data.model.ItemKind
import app.moreader.data.model.WorkSummary
import app.moreader.data.phone.PhoneIds
import app.moreader.data.repo.Mappers
import app.moreader.data.repo.toLoadError
import app.moreader.ui.common.CenteredProgress
import app.moreader.ui.common.CoverAspect
import app.moreader.ui.common.CoverImage
import app.moreader.ui.common.LocalServerProblem
import app.moreader.ui.common.MessageState
import app.moreader.ui.common.label
import app.moreader.ui.common.message
import app.moreader.ui.common.notOnPhone
import app.moreader.ui.common.volumeChapterLabel
import app.moreader.ui.phone.PhoneBadge

object LibraryTags {
    const val SHOW_HIDDEN = "library-show-hidden"
    const val GRID = "library-grid"
    const val SEARCH = "library-search"
    const val CONTINUE_ROW = "continue-row"
    const val CHIPS = "library-chips"
    const val ON_PHONE = "library-on-phone"
    const val ON_PHONE_GRID = "library-on-phone-grid"
    const val ADD_BOOKS = "library-add-books"

    fun view(view: LibraryView) = "library-view-${view.name}"
}

/**
 * The top of the Library tab (ADR 0023): search (its placeholder follows the view) and the account button, the Books ·
 * Series · Folders switch, and the filter chips, which hide while the list is scrolled down and come back on the way up.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun LibraryTop(
    view: LibraryView,
    onViewChange: (LibraryView) -> Unit,
    query: String,
    onQueryChange: (String) -> Unit,
    kind: ItemKind?,
    onKindChange: (ItemKind?) -> Unit,
    modifier: Modifier = Modifier,
    /** "Show hidden" (ADR 0014); null hides the chip. */
    onShowHiddenChange: ((Boolean) -> Unit)? = null,
    showHidden: Boolean = false,
    /** "On this phone" (ADR 0024); null hides the chip (the chip is for the Books view). */
    onPhoneChange: ((Boolean) -> Unit)? = null,
    onPhone: Boolean = false,
    chipsVisible: Boolean = true,
    /** After the search field: the account button (a "+" for adding books goes before it). */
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
    Column(modifier.padding(horizontal = 16.dp, vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            OutlinedTextField(
                value = query,
                onValueChange = onQueryChange,
                placeholder = { Text(placeholder, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                leadingIcon = { Icon(Icons.Filled.Search, contentDescription = null) },
                trailingIcon = {
                    if (query.isNotEmpty()) {
                        IconButton(onClick = { onQueryChange("") }) {
                            Icon(Icons.Filled.Close, contentDescription = stringResource(R.string.library_search_clear))
                        }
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
        SingleChoiceSegmentedButtonRow(Modifier.fillMaxWidth()) {
            LibraryView.entries.forEachIndexed { index, entry ->
                SegmentedButton(
                    selected = view == entry,
                    onClick = { onViewChange(entry) },
                    shape = SegmentedButtonDefaults.itemShape(index, LibraryView.entries.size),
                    modifier = Modifier.testTag(LibraryTags.view(entry)),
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
        AnimatedVisibility(chipsVisible) {
            LazyRow(Modifier.testTag(LibraryTags.CHIPS), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                item { KindChip(stringResource(R.string.filter_all), kind == null) { onKindChange(null) } }
                item { KindChip(ItemKind.Epub.label(), kind == ItemKind.Epub) { onKindChange(ItemKind.Epub) } }
                item { KindChip(ItemKind.Pdf.label(), kind == ItemKind.Pdf) { onKindChange(ItemKind.Pdf) } }
                item { KindChip(stringResource(R.string.filter_audio), kind == ItemKind.Audio) { onKindChange(ItemKind.Audio) } }
                item { KindChip(stringResource(R.string.filter_comic), kind == ItemKind.Comic) { onKindChange(ItemKind.Comic) } }
                if (onPhoneChange != null) {
                    item {
                        FilterChip(
                            selected = onPhone,
                            onClick = { onPhoneChange(!onPhone) },
                            label = { Text(stringResource(R.string.phone_chip)) },
                            modifier = Modifier.testTag(LibraryTags.ON_PHONE),
                        )
                    }
                }
                if (onShowHiddenChange != null) {
                    item {
                        FilterChip(
                            selected = showHidden,
                            onClick = { onShowHiddenChange(!showHidden) },
                            label = { Text(stringResource(R.string.filter_show_hidden)) },
                            modifier = Modifier.testTag(LibraryTags.SHOW_HIDDEN),
                        )
                    }
                }
            }
        }
    }
}

/** "+" in the top row of the Books view: adds books from the phone (ADR 0024). */
@Composable
fun AddBooksButton(onClick: () -> Unit) {
    IconButton(onClick = onClick, modifier = Modifier.testTag(LibraryTags.ADD_BOOKS)) {
        Icon(Icons.Filled.Add, contentDescription = stringResource(R.string.phone_add))
    }
}

/** Says whether the chips show: scrolling a list down hides them, scrolling up brings them back. */
@Composable
fun rememberHideOnScroll(key: Any): Pair<NestedScrollConnection, Boolean> {
    var visible by remember(key) { mutableStateOf(true) }
    val slop = with(LocalDensity.current) { SCROLL_SLOP.toPx() }
    val connection =
        remember(key, slop) {
            object : NestedScrollConnection {
                private var run = 0f

                override fun onPostScroll(
                    consumed: Offset,
                    available: Offset,
                    source: NestedScrollSource,
                ): Offset {
                    // Only what the list really scrolled counts: a list at its end does not toggle anything.
                    val moved = consumed.y
                    if (moved == 0f) return Offset.Zero
                    run = if (run * moved < 0) moved else run + moved
                    if (run < -slop) visible = false
                    if (run > slop) visible = true
                    return Offset.Zero
                }
            }
        }
    return connection to visible
}

private val SCROLL_SLOP = 32.dp

/** The books of the Library: the Continue row and the grid of works. Stateless. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun LibraryContent(
    works: LazyPagingItems<WorkSummary>,
    continueItems: List<ContinueItem>,
    /** A search or a chip is on: the Continue row is left out and an empty grid says so. */
    filtering: Boolean,
    selectedWorkId: Long?,
    onRefresh: () -> Unit,
    onOpenWork: (Long) -> Unit,
    modifier: Modifier = Modifier,
    gridState: LazyGridState = rememberLazyGridState(),
    minCellWidth: Int = 128,
    /** Works the user hid: marked in the grid when they are shown. */
    hiddenIds: Set<Long> = emptySet(),
    /** "Retry" after a failure: tries the server at once. */
    onRetry: () -> Unit = {},
    /** Books from the phone (ADR 0024), mixed into the list by title; they show even while the server does not answer. */
    phoneBooks: List<WorkSummary> = emptyList(),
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
                WorkGrid(works, emptyList(), selectedWorkId, onOpenWork, gridState, minCellWidth, hiddenIds, phoneBooks)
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
                MessageState(
                    title = stringResource(R.string.library_empty_search_title),
                    body = stringResource(R.string.library_empty_search_body),
                )
            }

            else -> {
                WorkGrid(
                    works,
                    continueItems.takeIf { !filtering }.orEmpty(),
                    selectedWorkId,
                    onOpenWork,
                    gridState,
                    minCellWidth,
                    hiddenIds,
                    phoneBooks,
                )
            }
        }
    }
}

/** "No connection: showing what is stored on this device." */
@Composable
fun OfflineBanner(
    /** Turns on the "On this phone" chip; null offers nothing. */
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

@Composable
private fun KindChip(
    label: String,
    selected: Boolean,
    onClick: () -> Unit,
) {
    FilterChip(selected = selected, onClick = onClick, label = { Text(label) })
}

@Composable
private fun WorkGrid(
    works: LazyPagingItems<WorkSummary>,
    continueItems: List<ContinueItem>,
    selectedWorkId: Long?,
    onOpenWork: (Long) -> Unit,
    gridState: LazyGridState,
    minCellWidth: Int,
    hiddenIds: Set<Long>,
    phoneBooks: List<WorkSummary>,
) {
    // Server pages arrive by title; the phone books are placed among the ones loaded (see [mixEntries]). The places hold
    // indexes into this snapshot of the list, and the lambdas below read the same snapshot: the live list may be shorter
    // by the time they run (a refresh), and is only asked for an item that is still in it.
    val snapshot = works.itemSnapshotList
    val entries =
        if (phoneBooks.isEmpty()) {
            null
        } else {
            mixEntries(
                (0 until snapshot.size).map { snapshot[it]?.title.orEmpty() },
                phoneBooks,
                complete = snapshot.isEmpty() || works.loadState.append.endOfPaginationReached,
            )
        }
    // Books that land above the first one on screen move it down: Compose keeps following that item. A list that was at
    // its top stays there.
    val atTop by remember(
        gridState,
    ) { derivedStateOf { gridState.firstVisibleItemIndex == 0 && gridState.firstVisibleItemScrollOffset == 0 } }
    val wasAtTop = atTop
    val places = entries?.map { it.phone?.id ?: snapshot.getOrNull(it.index)?.id }
    LaunchedEffect(places) { if (wasAtTop) gridState.requestScrollToItem(0) }
    LazyVerticalGrid(
        columns = GridCells.Adaptive(minCellWidth.dp),
        state = gridState,
        contentPadding = PaddingValues(16.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
        modifier = Modifier.fillMaxSize().testTag(LibraryTags.GRID),
    ) {
        if (continueItems.isNotEmpty()) {
            item(span = { GridItemSpan(maxLineSpan) }, key = "continue") {
                ContinueRow(continueItems, onOpenWork)
            }
        }
        if (entries == null) {
            items(count = works.itemCount, key = works.itemKey { it.id }) { index ->
                works[index]?.let { work ->
                    WorkCard(work, selected = work.id == selectedWorkId, hidden = work.id in hiddenIds, onClick = { onOpenWork(work.id) })
                }
            }
        } else {
            items(
                count = entries.size,
                key = { position ->
                    val e = entries[position]
                    e.phone?.id ?: snapshot.getOrNull(e.index)?.id ?: (Long.MIN_VALUE + e.index)
                },
            ) { position ->
                val entry = entries[position]
                // Only asked for (which loads more pages near it) while it is still in the live list.
                val work = entry.phone ?: if (entry.index < works.itemCount) works[entry.index] else snapshot.getOrNull(entry.index)
                if (work != null) {
                    WorkCard(work, selected = work.id == selectedWorkId, hidden = work.id in hiddenIds, onClick = { onOpenWork(work.id) })
                }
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
    onOpenWork: (Long) -> Unit,
) {
    Column(Modifier.testTag(LibraryTags.CONTINUE_ROW), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(stringResource(R.string.continue_title), style = MaterialTheme.typography.titleMedium)
        LazyRow(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            items(items, key = { it.itemId }) { entry ->
                Column(
                    Modifier
                        .width(112.dp)
                        .clip(RoundedCornerShape(8.dp))
                        .clickable { onOpenWork(entry.workId) }
                        .alpha(if (notOnPhone(entry.workId)) 0.4f else 1f),
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    Box {
                        CoverImage(entry.coverUrl, entry.title, Modifier.fillMaxWidth().aspectRatio(CoverAspect))
                        androidx.compose.material3.LinearProgressIndicator(
                            progress = { (entry.percent / 100.0).toFloat().coerceIn(0f, 1f) },
                            modifier = Modifier.align(Alignment.BottomCenter).fillMaxWidth().padding(6.dp),
                        )
                    }
                    Text(
                        entry.title,
                        style = MaterialTheme.typography.bodySmall,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Text(
                        "${entry.kind.label()} · " + stringResource(R.string.continue_item_percent, entry.percent.toInt()),
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
        }
    }
}

@Composable
internal fun WorkCard(
    work: WorkSummary,
    selected: Boolean,
    hidden: Boolean,
    onClick: () -> Unit,
) {
    val away = notOnPhone(work.id)
    val container = if (selected) MaterialTheme.colorScheme.primaryContainer else MaterialTheme.colorScheme.background
    Column(
        Modifier
            .clip(RoundedCornerShape(8.dp))
            .clickable(onClick = onClick)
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
            if (PhoneIds.isPhone(work.id)) PhoneBadge(Modifier.align(Alignment.TopEnd).padding(4.dp))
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
            work.kinds.map { it.label() }.joinToString(" · ") +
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
 * Where the phone books go among the server's (ADR 0024): the server's pages come by title, so each phone book stands
 * before the first loaded server book whose title sorts after its own. Phone books that sort after everything loaded so
 * far wait until the list has been read to its end, so scrolling down reaches them in their place; with no server book
 * loaded at all (still loading, or the server away) they all show.
 *
 * @param titles the titles of the loaded server books, in the server's order
 * @param phoneBooks sorted by title
 */
internal fun mixEntries(
    titles: List<String>,
    phoneBooks: List<WorkSummary>,
    complete: Boolean,
): List<MixEntry> {
    val entries = mutableListOf<MixEntry>()
    var next = 0
    for ((index, title) in titles.withIndex()) {
        val key = Mappers.sortKey(title)
        while (next < phoneBooks.size && Mappers.sortKey(phoneBooks[next].title) < key) entries += MixEntry(-1, phoneBooks[next++])
        entries += MixEntry(index)
    }
    if (complete) while (next < phoneBooks.size) entries += MixEntry(-1, phoneBooks[next++])
    return entries
}
