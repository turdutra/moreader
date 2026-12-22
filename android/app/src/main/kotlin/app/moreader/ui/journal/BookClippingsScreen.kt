package app.moreader.ui.journal

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.data.journal.ClippingGroup
import app.moreader.data.journal.ClippingOrder
import app.moreader.data.journal.ClippingRow
import app.moreader.data.journal.clippedVolumes
import app.moreader.data.journal.clippingRows
import app.moreader.data.journal.isComic
import app.moreader.ui.clippings.ClippingPicture
import app.moreader.ui.common.CenteredProgress
import app.moreader.ui.common.MessageState
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

private const val HIGHLIGHT_MS = 2_500L

/**
 * The clippings of one book (ADR 0023): newest first or in the book's order, narrowed by kind, each with its note,
 * edit, delete and "Open in book". A link to one clipping ([clippingId]) scrolls there and marks it; [workId] null
 * means the book is the linked clipping's. A book of a series can show the whole series, volume by volume ([volumes]
 * is its reading order when known).
 */
@Composable
fun BookClippingsScreen(
    state: JournalState,
    actions: JournalActions,
    workId: Long?,
    modifier: Modifier = Modifier,
    clippingId: String? = null,
    loadImage: ClippingImageLoader = { _, _, _ -> ClippingPicture.Unavailable },
    onBack: () -> Unit = {},
    volumes: List<Long> = emptyList(),
) {
    val data = state.data
    val book = workId ?: data?.clippings?.firstOrNull { it.id == clippingId }?.workId
    Column(modifier.fillMaxSize().testTag(JournalTags.BOOK_CLIPPINGS)) {
        // The book, or the series while the whole of it is listed.
        var seriesName by remember { mutableStateOf<String?>(null) }
        Row(Modifier.padding(horizontal = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            IconButton(onClick = onBack) {
                Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = stringResource(R.string.back))
            }
            val title = seriesName ?: book?.let { data?.book(it)?.title }.orEmpty()
            Text(
                title.ifEmpty { stringResource(R.string.clippings_title) },
                Modifier.weight(1f),
                style = MaterialTheme.typography.titleMedium,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
        }
        if (data == null) {
            CenteredProgress()
            return@Column
        }
        val kind = state.ui.clippingKind
        val order = state.ui.clippingOrder
        var query by rememberSaveable { mutableStateOf("") }
        // Null until the user chooses: then it holds while the page is open.
        var chosen by rememberSaveable { mutableStateOf<Boolean?>(null) }
        val inSeries = remember(data, book, volumes) { book?.let { data.clippedVolumes(it, volumes) }.orEmpty() }
        val hasSeries = inSeries.any { it != book }
        val whole = hasSeries && (chosen ?: (book != null && data.isComic(book)))
        val name = if (whole) inSeries.firstNotNullOfOrNull { data.book(it).seriesName?.takeIf(String::isNotBlank) } else null
        SideEffect { seriesName = name }
        val shown =
            remember(data, book, inSeries, whole, kind, order, query) {
                val books = if (whole) inSeries else listOfNotNull(book)
                data.clippingRows(books, whole, kind, order, query)
            }
        if (hasSeries) {
            SingleChoiceSegmentedButtonRow(Modifier.fillMaxWidth().padding(horizontal = 16.dp)) {
                listOf(false to R.string.this_book, true to R.string.whole_series).forEachIndexed { index, (value, label) ->
                    SegmentedButton(
                        selected = whole == value,
                        onClick = { chosen = value },
                        shape = SegmentedButtonDefaults.itemShape(index, 2),
                        modifier = Modifier.testTag(JournalTags.wholeSeries(value)),
                    ) { Text(stringResource(label)) }
                }
            }
        }
        OutlinedTextField(
            value = query,
            onValueChange = { query = it },
            placeholder = { Text(stringResource(R.string.search)) },
            leadingIcon = { Icon(Icons.Filled.Search, contentDescription = null) },
            trailingIcon = {
                if (query.isNotEmpty()) {
                    IconButton(onClick = { query = "" }) {
                        Icon(Icons.Filled.Close, contentDescription = stringResource(R.string.library_search_clear))
                    }
                }
            },
            singleLine = true,
            shape = RoundedCornerShape(28.dp),
            modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 4.dp).testTag(JournalTags.BOOK_CLIPPINGS_SEARCH),
        )
        Row(Modifier.padding(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Choose(
                JournalTags.BOOK_CLIPPINGS_KIND,
                kind,
                listOf<Pair<ClippingGroup?, String>>(null to stringResource(R.string.journal_kind_all)) +
                    ClippingGroup.entries.map { it to kindName(it) },
                actions.onClippingKind,
            )
            // A series is read volume by volume, each in its own order.
            if (!whole) {
                Choose(
                    JournalTags.BOOK_CLIPPINGS_ORDER,
                    order,
                    listOf(
                        ClippingOrder.Newest to stringResource(R.string.clippings_order_newest),
                        ClippingOrder.Book to stringResource(R.string.clippings_order_book),
                    ),
                    actions.onClippingOrder,
                )
            }
        }
        if (shown.isEmpty()) {
            if (kind != null || query.isNotBlank()) {
                MessageState(stringResource(R.string.journal_no_match), null)
            } else {
                MessageState(stringResource(R.string.journal_clippings_empty), stringResource(R.string.journal_clippings_empty_body))
            }
            return@Column
        }
        val list = rememberLazyListState()
        var highlighted by remember { mutableStateOf<String?>(null) }
        var followed by rememberSaveable { mutableStateOf(false) }
        val scope = rememberCoroutineScope()
        LaunchedEffect(clippingId, shown.size) {
            val id = clippingId.takeUnless { followed } ?: return@LaunchedEffect
            val index = shown.indexOfFirst { it.key == id }
            if (index < 0) return@LaunchedEffect
            followed = true
            scope.launch {
                list.scrollToItem(index)
                highlighted = id
                delay(HIGHLIGHT_MS)
                highlighted = null
            }
        }
        LazyColumn(
            state = list,
            contentPadding = PaddingValues(start = 16.dp, end = 16.dp, top = 8.dp, bottom = 24.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
            modifier = Modifier.fillMaxSize().testTag(JournalTags.LIST),
        ) {
            items(shown, key = { it.key }, contentType = { it::class }) { row ->
                when (row) {
                    is ClippingRow.Volume -> {
                        VolumeHeading(row, data.book(row.workId).gone, actions)
                    }

                    is ClippingRow.Item -> {
                        val clipping = row.clipping
                        ClippingCard(clipping, loadImage, actions, highlighted == clipping.id, Modifier.fillMaxWidth())
                    }
                }
            }
        }
    }
    NoteDialog(state, actions)
}

/** A volume's title over its clippings: it opens the book, unless its files are gone. */
@Composable
private fun VolumeHeading(
    row: ClippingRow.Volume,
    gone: Boolean,
    actions: JournalActions,
) {
    Column(
        Modifier
            .fillMaxWidth()
            .testTag(JournalTags.volume(row.workId))
            .clickable(enabled = !gone) { actions.onOpenBook(row.workId) },
    ) {
        Text(row.title, style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.primary)
        if (gone) {
            Text(
                stringResource(R.string.book_gone),
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

@Composable
private fun kindName(group: ClippingGroup): String =
    stringResource(
        when (group) {
            ClippingGroup.Quotes -> R.string.journal_kind_quotes
            ClippingGroup.Images -> R.string.journal_kind_images
            ClippingGroup.Moments -> R.string.journal_kind_moments
        },
    )

/** A button that names the choice and offers the others. */
@Composable
private fun <T> Choose(
    tag: String,
    selected: T,
    options: List<Pair<T, String>>,
    onSelect: (T) -> Unit,
) {
    var open by remember { mutableStateOf(false) }
    Box {
        TextButton(onClick = { open = true }, modifier = Modifier.testTag(tag)) {
            Text(options.first { it.first == selected }.second + " ▾")
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            options.forEach { (option, name) ->
                DropdownMenuItem(
                    text = { Text(name) },
                    trailingIcon = if (option == selected) ({ Text("✓") }) else null,
                    onClick = {
                        open = false
                        onSelect(option)
                    },
                )
            }
        }
    }
}
