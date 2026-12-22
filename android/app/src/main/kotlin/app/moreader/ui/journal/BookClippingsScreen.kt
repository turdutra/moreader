package app.moreader.ui.journal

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
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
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
import app.moreader.data.journal.ofBook
import app.moreader.ui.clippings.ClippingPicture
import app.moreader.ui.common.CenteredProgress
import app.moreader.ui.common.MessageState
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

private const val HIGHLIGHT_MS = 2_500L

/**
 * The clippings of one book (ADR 0023): newest first or in the book's order, narrowed by kind, each with its note,
 * edit, delete and "Open in book". A link to one clipping ([clippingId]) scrolls there and marks it; [workId] null
 * means the book is the linked clipping's.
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
) {
    val data = state.data
    val book = workId ?: data?.clippings?.firstOrNull { it.id == clippingId }?.workId
    Column(modifier.fillMaxSize().testTag(JournalTags.BOOK_CLIPPINGS)) {
        Row(Modifier.padding(horizontal = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            IconButton(onClick = onBack) {
                Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = stringResource(R.string.back))
            }
            val title = book?.let { data?.book(it)?.title }.orEmpty()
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
        val shown = book?.let { data.clippings.ofBook(it, kind, order) }.orEmpty()
        Row(Modifier.padding(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Choose(
                JournalTags.BOOK_CLIPPINGS_KIND,
                kind,
                listOf<Pair<ClippingGroup?, String>>(null to stringResource(R.string.journal_kind_all)) +
                    ClippingGroup.entries.map { it to kindName(it) },
                actions.onClippingKind,
            )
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
        if (shown.isEmpty()) {
            if (kind != null) {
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
            val index = shown.indexOfFirst { it.id == id }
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
            items(shown, key = { it.id }) { clipping ->
                ClippingCard(clipping, loadImage, actions, highlighted == clipping.id, Modifier.fillMaxWidth())
            }
        }
    }
    NoteDialog(state, actions)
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
