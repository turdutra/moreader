package app.moreader.ui.series

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.Button
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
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
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.data.model.SeriesDetail
import app.moreader.data.model.SeriesSummary
import app.moreader.data.model.SeriesVolume
import app.moreader.data.repo.SeriesOrder
import app.moreader.data.repo.SimilarBook
import app.moreader.ui.common.CenteredProgress
import app.moreader.ui.common.CoverAspect
import app.moreader.ui.common.CoverImage
import app.moreader.ui.common.LocalOffline
import app.moreader.ui.common.MessageState
import app.moreader.ui.common.OfflineLine
import app.moreader.ui.common.SourceCredit
import app.moreader.ui.common.TagChips
import app.moreader.ui.common.label
import app.moreader.ui.common.message
import app.moreader.ui.common.notOnPhone
import app.moreader.ui.common.seriesNotOnPhone
import app.moreader.ui.common.volumeChapterLabel
import app.moreader.ui.detail.Description
import app.moreader.ui.library.CardSelection
import app.moreader.ui.library.SelectionMark
import app.moreader.ui.library.selectableCard
import app.moreader.ui.phone.CopyBadge
import app.moreader.ui.similar.SimilarRow

object SeriesTags {
    const val LIST = "series-list"
    const val SEARCH = "series-search"
    const val CONTINUE = "series-continue"
    const val COMPLETENESS = "series-completeness"
    const val VOLUMES = "series-volumes"
    const val MENU = "series-menu"
    const val IDENTIFY = "series-identify"
    const val REPEATED = "series-repeated-pages"

    fun card(id: Long) = "series-$id"

    fun volume(workId: Long) = "volume-$workId"
}

/** The Series tab: a searchable grid of series, loaded a page at a time. */
@Composable
fun SeriesListScreen(
    state: SeriesListState,
    onQueryChange: (String) -> Unit,
    onOpen: (Long) -> Unit,
    onLoadMore: () -> Unit,
    onRetry: () -> Unit,
    modifier: Modifier = Modifier,
    /** False where the Library draws the search field itself. */
    showSearch: Boolean = true,
    /** With a chip on: how many volumes of each series match, and what they are called; series with none are left out. */
    matching: Map<Long, Int>? = null,
    matchLabel: String = "",
    selection: CardSelection? = null,
) {
    val focus = LocalFocusManager.current
    val items = if (matching == null) state.items else state.items.filter { (matching[it.id] ?: 0) > 0 }
    // A page the chip empties would never scroll to its end: fetch on.
    LaunchedEffect(items.isEmpty(), state.items.size, matching) {
        if (matching != null && items.isEmpty() && !state.endReached) onLoadMore()
    }
    Column(modifier.fillMaxSize()) {
        if (showSearch) {
            OutlinedTextField(
                value = state.query,
                onValueChange = onQueryChange,
                placeholder = { Text(stringResource(R.string.series_search)) },
                leadingIcon = { Icon(Icons.Filled.Search, contentDescription = null) },
                trailingIcon = {
                    if (state.query.isNotEmpty()) {
                        IconButton(onClick = { onQueryChange("") }) {
                            Icon(Icons.Filled.Close, contentDescription = stringResource(R.string.library_search_clear))
                        }
                    }
                },
                singleLine = true,
                shape = RoundedCornerShape(28.dp),
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                keyboardActions = KeyboardActions(onSearch = { focus.clearFocus() }),
                modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp).testTag(SeriesTags.SEARCH),
            )
        }
        when {
            items.isEmpty() && (state.loading || (matching != null && !state.endReached && state.error == null)) -> {
                CenteredProgress()
            }

            state.items.isEmpty() && state.error != null -> {
                MessageState(
                    stringResource(R.string.series_error_title),
                    state.error.message(),
                    actionLabel = stringResource(R.string.retry),
                    onAction = onRetry,
                )
            }

            items.isEmpty() && matching != null -> {
                MessageState(
                    stringResource(R.string.library_empty_search_title),
                    stringResource(R.string.library_empty_search_body),
                )
            }

            state.items.isEmpty() -> {
                MessageState(
                    stringResource(if (state.query.isBlank()) R.string.series_empty_title else R.string.library_empty_search_title),
                    stringResource(if (state.query.isBlank()) R.string.series_empty_body else R.string.library_empty_search_body),
                )
            }

            else -> {
                SeriesGrid(state.copy(items = items), onOpen, onLoadMore, onRetry, matching, matchLabel, selection)
            }
        }
    }
}

@Composable
private fun SeriesGrid(
    state: SeriesListState,
    onOpen: (Long) -> Unit,
    onLoadMore: () -> Unit,
    onRetry: () -> Unit,
    matching: Map<Long, Int>?,
    matchLabel: String,
    selection: CardSelection?,
) {
    val grid = rememberLazyGridState()
    val nearEnd by remember {
        derivedStateOf {
            (
                grid.layoutInfo.visibleItemsInfo
                    .lastOrNull()
                    ?.index ?: 0
            ) >= state.items.size - 6
        }
    }
    LaunchedEffect(nearEnd, state.items.size) { if (nearEnd) onLoadMore() }
    LazyVerticalGrid(
        columns = GridCells.Adaptive(128.dp),
        state = grid,
        contentPadding = PaddingValues(16.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
        modifier = Modifier.fillMaxSize().testTag(SeriesTags.LIST),
    ) {
        items(state.items, key = { it.id }) { series ->
            SeriesCard(series, matching?.get(series.id), matchLabel, onClick = { onOpen(series.id) }, selection)
        }
        if (state.error != null) {
            item(span = { GridItemSpan(maxLineSpan) }, key = "error") {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Text(stringResource(R.string.series_load_more_failed), Modifier.weight(1f))
                    androidx.compose.material3.TextButton(onClick = onRetry) { Text(stringResource(R.string.retry)) }
                }
            }
        }
    }
}

@Composable
private fun SeriesCard(
    series: SeriesSummary,
    matched: Int?,
    matchLabel: String,
    onClick: () -> Unit,
    selection: CardSelection?,
) {
    val away = seriesNotOnPhone(series.id)
    Column(
        Modifier
            .selectableCard(series.id, selection, onClick)
            .alpha(if (away) 0.4f else 1f)
            .testTag(SeriesTags.card(series.id)),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Box {
            StackedCover(series)
            SelectionMark(series.id, selection, Modifier.align(Alignment.TopStart))
        }
        Text(series.name, style = MaterialTheme.typography.bodyMedium, maxLines = 2, overflow = TextOverflow.Ellipsis)
        Text(
            if (matched != null) {
                stringResource(R.string.series_matching_count, matched, series.workCount, matchLabel)
            } else {
                stringResource(R.string.series_read_count, series.finishedCount, series.workCount)
            } + if (away) " · " + stringResource(R.string.not_on_phone) else "",
            style = MaterialTheme.typography.labelSmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

/** The cover with the edges of the other volumes showing behind it. */
@Composable
private fun StackedCover(series: SeriesSummary) {
    val shade = MaterialTheme.colorScheme.outlineVariant
    Box(Modifier.fillMaxWidth()) {
        val behind = (series.workCount - 1).coerceIn(0, 2)
        for (depth in behind downTo 1) {
            Box(
                Modifier
                    .matchParentSize()
                    .padding(start = (6 * depth).dp, end = (6 * (2 - depth)).dp, top = (6 * (2 - depth)).dp, bottom = (6 * depth).dp)
                    .background(shade.copy(alpha = if (depth == 1) 0.8f else 0.5f), RoundedCornerShape(8.dp)),
            )
        }
        CoverImage(
            series.coverUrl,
            series.name,
            Modifier.fillMaxWidth().padding(end = (6 * behind).dp, top = (6 * behind).dp).aspectRatio(CoverAspect),
        )
    }
}

/** A series with its volumes and chapters in server order, how far you got in each, and a Continue button. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SeriesDetailScreen(
    state: SeriesDetailState,
    onBack: () -> Unit,
    onRetry: () -> Unit,
    onOpenVolume: (SeriesVolume) -> Unit,
    modifier: Modifier = Modifier,
    /** Downloads every volume (after a size confirmation); null hides the button. */
    onDownloadAll: (() -> Unit)? = null,
    /** "Identify…" for a comic series, through this volume. */
    onIdentify: ((workId: Long) -> Unit)? = null,
    /** "Repeated pages…" (ADR 0039 slice 13), for the same users. */
    onRepeatedPages: (() -> Unit)? = null,
    /** A tap on a genre: the Library with only that one. */
    onGenre: ((slug: String) -> Unit)? = null,
    /** "Similar books" (ADR 0027), after the volumes; nothing is shown without any. */
    similar: List<SimilarBook> = emptyList(),
    onOpenSimilar: (workId: Long) -> Unit = {},
) {
    Scaffold(
        modifier = modifier,
        containerColor = MaterialTheme.colorScheme.background,
        topBar = {
            TopAppBar(
                title = { Text(state.series?.name.orEmpty(), maxLines = 1, overflow = TextOverflow.Ellipsis) },
                navigationIcon = {
                    IconButton(onClick = onBack) {
                        Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = stringResource(R.string.back))
                    }
                },
                actions = {
                    if (onDownloadAll != null && state.series != null) {
                        TextButton(onClick = onDownloadAll, modifier = Modifier.testTag("series-download-all")) {
                            Text(stringResource(R.string.series_download_all))
                        }
                    }
                    val identify = state.identifyWorkId
                    if (onIdentify != null && identify != null) SeriesMenu(onRepeatedPages) { onIdentify(identify) }
                },
            )
        },
    ) { padding ->
        Column(Modifier.padding(padding).fillMaxSize()) {
            val series = state.series
            OfflineLine()
            when {
                series != null -> {
                    SeriesBody(series, onOpenVolume, onGenre, similar, onOpenSimilar)
                }

                state.error != null -> {
                    MessageState(
                        stringResource(R.string.error_unexpected),
                        state.error.message(),
                        actionLabel = stringResource(R.string.retry),
                        onAction = onRetry,
                    )
                }

                else -> {
                    CenteredProgress()
                }
            }
        }
    }
}

/** The series page's menu (ADR 0029); "Identify" needs the server. */
@Composable
private fun SeriesMenu(
    onRepeatedPages: (() -> Unit)?,
    onIdentify: () -> Unit,
) {
    var open by remember { mutableStateOf(false) }
    val offline = LocalOffline.current
    Box {
        IconButton(onClick = { open = true }, modifier = Modifier.testTag(SeriesTags.MENU)) {
            Icon(Icons.Filled.MoreVert, contentDescription = stringResource(R.string.gear_menu))
        }
        DropdownMenu(open, onDismissRequest = { open = false }) {
            DropdownMenuItem(
                text = {
                    Column {
                        Text(stringResource(R.string.gear_identify))
                        if (offline) Text(stringResource(R.string.gear_identify_offline), style = MaterialTheme.typography.bodySmall)
                    }
                },
                enabled = !offline,
                onClick = {
                    open = false
                    onIdentify()
                },
                modifier = Modifier.testTag(SeriesTags.IDENTIFY),
            )
            if (onRepeatedPages != null) {
                DropdownMenuItem(
                    text = { Text(stringResource(R.string.repeated_pages_menu)) },
                    enabled = !offline,
                    onClick = {
                        open = false
                        onRepeatedPages()
                    },
                    modifier = Modifier.testTag(SeriesTags.REPEATED),
                )
            }
        }
    }
}

@Composable
private fun SeriesBody(
    series: SeriesDetail,
    onOpenVolume: (SeriesVolume) -> Unit,
    onGenre: ((String) -> Unit)?,
    similar: List<SimilarBook>,
    onOpenSimilar: (Long) -> Unit,
) {
    val target = SeriesOrder.firstUnfinished(series.volumes) ?: SeriesOrder.first(series.volumes)
    val started = SeriesOrder.started(series.volumes)
    LazyColumn(
        contentPadding = PaddingValues(16.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
        modifier = Modifier.fillMaxSize().testTag(SeriesTags.VOLUMES),
    ) {
        item {
            Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Row(horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                    CoverImage(series.coverUrl, series.name, Modifier.width(110.dp).aspectRatio(CoverAspect))
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        if (series.authors.isNotEmpty()) Text(stringResource(R.string.detail_authors, series.authors.joinToString(", ")))
                        Text(
                            stringResource(R.string.series_read_count, series.finishedCount, series.workCount),
                            color = MaterialTheme.colorScheme.primary,
                        )
                        completenessLine(series.completeness)?.let {
                            Text(it, style = MaterialTheme.typography.bodySmall, modifier = Modifier.testTag(SeriesTags.COMPLETENESS))
                        }
                        series.publishedYear?.let { Text(it.toString(), style = MaterialTheme.typography.bodySmall) }
                        series.readingDirection?.let { Text(it.label(), style = MaterialTheme.typography.bodySmall) }
                        series.ageRating?.let {
                            Text(
                                stringResource(R.string.detail_age_rating, it),
                                style = MaterialTheme.typography.bodySmall,
                            )
                        }
                    }
                }
                TagChips(series.genres, series.tags, onGenre)
                series.description?.let {
                    Description(it, lines = 3)
                    series.source?.let { source -> SourceCredit(source) }
                }
                if (target != null) {
                    val name = volumeChapterLabel(target.volumeNumber, target.chapterNumber, target.volumeEnd, target.chapterEnd)
                        ?: target.title
                    Button(
                        onClick = { onOpenVolume(target) },
                        modifier = Modifier.fillMaxWidth().padding(top = 8.dp).testTag(SeriesTags.CONTINUE),
                    ) {
                        Icon(Icons.Filled.PlayArrow, contentDescription = null)
                        Text(stringResource(if (started) R.string.series_continue else R.string.series_start, name))
                    }
                }
            }
        }
        items(series.volumes, key = { it.workId }) { volume ->
            VolumeRow(volume, onClick = { onOpenVolume(volume) })
            HorizontalDivider()
        }
        if (similar.isNotEmpty()) {
            item(key = "similar") { SimilarRow(stringResource(R.string.similar_books), similar, onOpenSimilar) }
        }
    }
}

@Composable
private fun VolumeRow(
    volume: SeriesVolume,
    onClick: () -> Unit,
) {
    val number = volumeChapterLabel(volume.volumeNumber, volume.chapterNumber, volume.volumeEnd, volume.chapterEnd)
    val away = notOnPhone(volume.workId)
    Row(
        Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick)
            .alpha(if (away) 0.4f else 1f)
            .padding(vertical = 4.dp)
            .testTag(SeriesTags.volume(volume.workId)),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box {
            CoverImage(volume.coverUrl, volume.title, Modifier.width(48.dp).aspectRatio(CoverAspect))
            CopyBadge(volume.workId, Modifier.align(Alignment.TopEnd).padding(2.dp))
        }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(number ?: volume.title, style = MaterialTheme.typography.titleSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
            val second = if (number != null) volume.subtitle ?: volume.title else volume.subtitle
            if (second != null) {
                Text(
                    second,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            val percent = volume.progressPercent
            if (percent != null && percent > 0 && !volume.finished) {
                LinearProgressIndicator(progress = { (percent / 100).toFloat().coerceIn(0f, 1f) }, modifier = Modifier.fillMaxWidth())
            }
        }
        val status =
            when {
                away -> stringResource(R.string.not_on_phone)
                volume.missing -> stringResource(R.string.work_missing)
                volume.finished -> stringResource(R.string.status_finished)
                (volume.progressPercent ?: 0.0) > 0 -> stringResource(R.string.continue_item_percent, volume.progressPercent!!.toInt())
                else -> null
            }
        if (status != null) {
            Text(
                status,
                style = MaterialTheme.typography.labelSmall,
                color = if (volume.missing) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}
