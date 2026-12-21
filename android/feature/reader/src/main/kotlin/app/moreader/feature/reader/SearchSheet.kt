package app.moreader.feature.reader

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import app.moreader.feature.reader.marks.SearchHit
import app.moreader.feature.reader.marks.SearchState

object SearchTags {
    const val SHEET = "reader-search-sheet"
    const val FIELD = "reader-search-field"
    const val GO = "reader-search-go"
    const val BAR = "reader-search-bar"
    const val CLOSE = "reader-search-close"

    fun hit(index: Int) = "reader-search-hit-$index"
}

/** The words to look for and the hits with their context. */
@Composable
internal fun SearchList(
    state: SearchState,
    onSearch: (String) -> Unit,
    onPick: (Int) -> Unit,
    modifier: Modifier = Modifier,
) {
    var query by rememberSaveable { mutableStateOf(state.query) }
    val valid = query.trim().length >= SearchState.MIN_QUERY

    fun go() {
        if (valid) onSearch(query.trim())
    }
    Column(modifier.fillMaxWidth().testTag(SearchTags.SHEET)) {
        OutlinedTextField(
            value = query,
            onValueChange = { query = it.take(SearchState.MAX_QUERY) },
            label = { Text(stringResource(R.string.reader_search_hint)) },
            singleLine = true,
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
            keyboardActions = KeyboardActions(onSearch = { go() }),
            trailingIcon = {
                IconButton(onClick = ::go, enabled = valid, modifier = Modifier.testTag(SearchTags.GO)) {
                    Icon(Icons.Filled.Search, contentDescription = stringResource(R.string.reader_search_go))
                }
            },
            modifier = Modifier.fillMaxWidth().padding(horizontal = 20.dp).testTag(SearchTags.FIELD),
        )
        if (state.running) LinearProgressIndicator(Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 8.dp))
        val message =
            when {
                state.failed -> stringResource(R.string.reader_search_failed)
                state.running && state.hits.isEmpty() -> stringResource(R.string.reader_search_running)
                state.query.isNotEmpty() && state.hits.isEmpty() -> stringResource(R.string.reader_search_none)
                state.truncated -> stringResource(R.string.reader_search_truncated, SearchState.MAX_HITS)
                query.isNotEmpty() && !valid -> stringResource(R.string.reader_search_short)
                else -> null
            }
        message?.let { Text(it, Modifier.padding(horizontal = 20.dp, vertical = 8.dp), style = MaterialTheme.typography.bodySmall) }
        LazyColumn(Modifier.fillMaxWidth()) {
            itemsIndexed(state.hits) { index, hit ->
                HitRow(hit, Modifier.clickable { onPick(index) }.testTag(SearchTags.hit(index)))
                HorizontalDivider()
            }
        }
    }
}

@Composable
private fun HitRow(
    hit: SearchHit,
    modifier: Modifier = Modifier,
) {
    Column(modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 10.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
        hit.chapter?.let {
            Text(it, style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1)
        }
        Text(
            buildAnnotatedString {
                append(hit.before.takeLast(CONTEXT_SHOWN))
                withStyle(SpanStyle(fontWeight = FontWeight.Bold, color = MaterialTheme.colorScheme.primary)) { append(hit.match) }
                append(hit.after.take(CONTEXT_SHOWN))
            },
            style = MaterialTheme.typography.bodyMedium,
            maxLines = 3,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

private const val CONTEXT_SHOWN = 60

/** Over the page after a hit was picked: the previous and next one, the list again, and the end of the search. */
@Composable
internal fun SearchBar(
    index: Int,
    count: Int,
    onPrevious: () -> Unit,
    onNext: () -> Unit,
    onList: () -> Unit,
    onClose: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Surface(modifier.fillMaxWidth().testTag(SearchTags.BAR), color = MaterialTheme.colorScheme.surface, shadowElevation = 4.dp) {
        Row(Modifier.padding(horizontal = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            IconButton(onClick = onPrevious, enabled = index > 0) {
                Icon(ReaderIcons.Previous, contentDescription = stringResource(R.string.reader_search_previous))
            }
            TextButton(onClick = onList, modifier = Modifier.weight(1f)) {
                Text(stringResource(R.string.reader_search_result_of, index + 1, count))
            }
            IconButton(onClick = onNext, enabled = index + 1 < count) {
                Icon(ReaderIcons.Next, contentDescription = stringResource(R.string.reader_search_next))
            }
            IconButton(onClick = onClose, modifier = Modifier.testTag(SearchTags.CLOSE)) {
                Icon(Icons.Filled.Close, contentDescription = stringResource(R.string.reader_search_close))
            }
        }
    }
}
