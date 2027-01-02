package app.moreader.ui.journal

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.data.api.WordDto
import app.moreader.ui.common.message
import app.moreader.ui.lang.languageName

object WordsTags {
    const val SCREEN = "words"
    const val SEARCH = "words-search"
    const val MENU = "words-menu"
    const val MORE = "words-more"

    fun word(id: String) = "words-word-$id"

    fun known(id: String) = "words-known-$id"

    fun delete(id: String) = "words-delete-$id"

    fun open(id: String) = "words-open-$id"
}

data class WordsActions(
    val onBack: () -> Unit,
    val onSearch: (String) -> Unit,
    val onFilter: (Boolean?) -> Unit,
    val onMore: () -> Unit,
    val onRetry: () -> Unit,
    val onKnown: (WordDto, Boolean) -> Unit,
    val onDelete: (WordDto) -> Unit,
    val onOpen: (WordDto) -> Unit,
    /** `csv` or `anki`. */
    val onExport: (String) -> Unit,
)

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun WordsScreen(
    state: WordsState,
    actions: WordsActions,
    modifier: Modifier = Modifier,
) {
    var deleting by remember { mutableStateOf<WordDto?>(null) }
    var menu by remember { mutableStateOf(false) }
    Scaffold(
        modifier = modifier.testTag(WordsTags.SCREEN),
        containerColor = MaterialTheme.colorScheme.background,
        topBar = {
            TopAppBar(
                title = { Text(stringResource(R.string.words_title)) },
                navigationIcon = {
                    IconButton(onClick = actions.onBack) {
                        Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = stringResource(R.string.back))
                    }
                },
                actions = {
                    Box {
                        IconButton(onClick = { menu = true }, modifier = Modifier.testTag(WordsTags.MENU)) {
                            Icon(Icons.Filled.MoreVert, contentDescription = stringResource(R.string.words_export))
                        }
                        DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                            for ((format, label) in listOf("csv" to R.string.words_export_csv, "anki" to R.string.words_export_anki)) {
                                DropdownMenuItem(
                                    text = { Text(stringResource(label)) },
                                    onClick = {
                                        menu = false
                                        actions.onExport(format)
                                    },
                                )
                            }
                        }
                    }
                },
            )
        },
    ) { padding ->
        Column(Modifier.padding(padding).fillMaxSize()) {
            OutlinedTextField(
                value = state.query,
                onValueChange = actions.onSearch,
                label = { Text(stringResource(R.string.words_search)) },
                singleLine = true,
                modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp).testTag(WordsTags.SEARCH),
            )
            Row(Modifier.padding(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                listOf(null to R.string.words_all, false to R.string.words_not_known, true to R.string.words_known)
                    .forEach { (known, label) ->
                        FilterChip(state.known == known, { actions.onFilter(known) }, { Text(stringResource(label)) })
                    }
            }
            if (state.offline) Line(stringResource(R.string.words_offline))
            state.error?.let {
                Line(it.message())
                TextButton(onClick = actions.onRetry, Modifier.padding(horizontal = 8.dp)) { Text(stringResource(R.string.retry)) }
            }
            if (!state.loading && state.error == null && state.words.isEmpty()) {
                Line(stringResource(if (state.query.isBlank() && state.known == null) R.string.words_empty else R.string.words_none_found))
            }
            LazyColumn(Modifier.fillMaxSize()) {
                items(state.words, key = WordDto::id) { word ->
                    WordRow(word, actions, onDelete = { deleting = word })
                    HorizontalDivider()
                }
                if (state.loading) {
                    item { Box(Modifier.fillMaxWidth().padding(16.dp), Alignment.Center) { CircularProgressIndicator() } }
                } else if (state.words.size < state.total) {
                    item {
                        TextButton(onClick = actions.onMore, Modifier.padding(8.dp).testTag(WordsTags.MORE)) {
                            Text(stringResource(R.string.words_more))
                        }
                    }
                }
            }
        }
    }
    deleting?.let { word ->
        AlertDialog(
            onDismissRequest = { deleting = null },
            title = { Text(stringResource(R.string.words_delete_title, word.word)) },
            confirmButton = {
                TextButton(onClick = {
                    deleting = null
                    actions.onDelete(word)
                }) { Text(stringResource(R.string.words_delete)) }
            },
            dismissButton = { TextButton(onClick = { deleting = null }) { Text(stringResource(R.string.cancel)) } },
        )
    }
}

@Composable
private fun Line(text: String) {
    Text(
        text,
        Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
        style = MaterialTheme.typography.bodyMedium,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
    )
}

@Composable
private fun WordRow(
    word: WordDto,
    actions: WordsActions,
    onDelete: () -> Unit,
) {
    Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp).testTag(WordsTags.word(word.id))) {
        Text(word.word, style = MaterialTheme.typography.titleMedium)
        word.sentence?.takeIf { it.isNotBlank() }?.let {
            Text(it, style = MaterialTheme.typography.bodyMedium, fontStyle = FontStyle.Italic)
        }
        val times = word.count.toInt()
        Text(
            listOfNotNull(
                word.workTitle,
                languageName(word.language).takeIf { word.language != "und" },
                if (times > 1) pluralStringResource(R.plurals.words_times, times, times) else null,
            ).joinToString(" · "),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Row(verticalAlignment = Alignment.CenterVertically) {
            FilterChip(
                selected = word.known,
                onClick = { actions.onKnown(word, !word.known) },
                label = { Text(stringResource(R.string.words_known)) },
                modifier = Modifier.testTag(WordsTags.known(word.id)),
            )
            if (word.itemId != null && word.locator != null) {
                TextButton(onClick = { actions.onOpen(word) }, modifier = Modifier.testTag(WordsTags.open(word.id))) {
                    Text(stringResource(R.string.words_open))
                }
            }
            TextButton(onClick = onDelete, modifier = Modifier.testTag(WordsTags.delete(word.id))) {
                Text(stringResource(R.string.words_delete))
            }
        }
    }
}
