package app.moreader.ui.identify

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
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
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.data.model.Candidate
import app.moreader.data.repo.LoadError
import app.moreader.ui.common.CoverAspect
import app.moreader.ui.common.CoverImage
import app.moreader.ui.common.message

object IdentifyTags {
    const val TITLE = "identify-title"
    const val AUTHOR = "identify-author"
    const val ISBN = "identify-isbn"
    const val SEARCH = "identify-search"
    const val LIST = "identify-list"
    const val ERROR = "identify-error"
    const val CONFIRM = "identify-confirm"
    const val NO_MATCH = "identify-no-match"
    const val NO_MATCH_CONFIRM = "identify-no-match-confirm"

    fun candidate(candidate: Candidate) = "identify-candidate-${candidate.provider}-${candidate.externalId}"
}

/** What the screen does; the ViewModel in the app, a log in tests. */
data class IdentifyActions(
    val onTitle: (String) -> Unit,
    val onAuthor: (String) -> Unit,
    val onIsbn: (String) -> Unit,
    val onSearch: () -> Unit,
    val onChoose: (Candidate) -> Unit,
    val onApply: () -> Unit,
    val onAskNoMatch: () -> Unit,
    val onNoMatch: () -> Unit,
    val onDismiss: () -> Unit,
)

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun IdentifyScreen(
    state: IdentifyState,
    title: String,
    author: String,
    isbn: String,
    actions: IdentifyActions,
    onBack: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Scaffold(
        modifier = modifier,
        containerColor = MaterialTheme.colorScheme.background,
        topBar = {
            TopAppBar(
                title = { Text(stringResource(R.string.identify_title)) },
                navigationIcon = {
                    IconButton(onClick = onBack) {
                        Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = stringResource(R.string.back))
                    }
                },
            )
        },
    ) { padding ->
        LazyColumn(
            Modifier
                .padding(padding)
                .fillMaxSize()
                .imePadding()
                .testTag(IdentifyTags.LIST),
            contentPadding = PaddingValues(16.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            item(key = "form") { Form(state, title, author, isbn, actions) }
            if (state.busy || state.saving) {
                item(key = "busy") { LinearProgressIndicator(Modifier.fillMaxWidth()) }
            }
            state.error?.let { error ->
                item(key = "error") {
                    Text(
                        identifyMessage(error),
                        color = MaterialTheme.colorScheme.error,
                        modifier = Modifier.testTag(IdentifyTags.ERROR),
                    )
                }
            }
            items(state.problems, key = { "problem-$it" }) {
                Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.error)
            }
            state.candidates?.let { candidates ->
                item(key = "heading") {
                    if (candidates.isEmpty()) {
                        Text(stringResource(R.string.identify_nothing))
                    } else {
                        Column {
                            Text(
                                stringResource(if (state.searched) R.string.identify_results else R.string.identify_suggested),
                                style = MaterialTheme.typography.titleMedium,
                            )
                            Text(
                                stringResource(R.string.identify_hint),
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                }
                items(candidates, key = { "${it.provider}/${it.externalId}" }) { candidate ->
                    CandidateRow(candidate, enabled = !state.saving) { actions.onChoose(candidate) }
                }
                item(key = "none") {
                    TextButton(
                        onClick = actions.onAskNoMatch,
                        enabled = !state.saving,
                        modifier = Modifier.testTag(IdentifyTags.NO_MATCH),
                    ) {
                        Text(stringResource(R.string.identify_none))
                    }
                }
            }
        }
    }

    state.confirm?.let { candidate ->
        AlertDialog(
            onDismissRequest = actions.onDismiss,
            title = { Text(stringResource(R.string.identify_confirm_title)) },
            text = { SeriesWide(state, stringResource(R.string.identify_confirm_body, candidate.title)) },
            confirmButton = {
                TextButton(onClick = actions.onApply, modifier = Modifier.testTag(IdentifyTags.CONFIRM)) {
                    Text(stringResource(R.string.identify_confirm_use))
                }
            },
            dismissButton = { TextButton(onClick = actions.onDismiss) { Text(stringResource(R.string.cancel)) } },
        )
    }
    if (state.confirmNoMatch) {
        AlertDialog(
            onDismissRequest = actions.onDismiss,
            title = { Text(stringResource(R.string.identify_none_title)) },
            text = { SeriesWide(state, stringResource(R.string.identify_none_body)) },
            confirmButton = {
                TextButton(onClick = actions.onNoMatch, modifier = Modifier.testTag(IdentifyTags.NO_MATCH_CONFIRM)) {
                    Text(stringResource(R.string.identify_none_confirm))
                }
            },
            dismissButton = { TextButton(onClick = actions.onDismiss) { Text(stringResource(R.string.cancel)) } },
        )
    }
}

/** What a confirmation says, with what else it touches. */
@Composable
private fun SeriesWide(
    state: IdentifyState,
    body: String,
) {
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(body)
        if (state.inSeries) Text(stringResource(R.string.identify_series_note))
    }
}

@Composable
private fun Form(
    state: IdentifyState,
    title: String,
    author: String,
    isbn: String,
    actions: IdentifyActions,
) {
    val options = KeyboardOptions(imeAction = ImeAction.Search)
    val search = KeyboardActions(onSearch = { actions.onSearch() })
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        if (state.inSeries) Text(stringResource(R.string.identify_series_note))
        OutlinedTextField(
            value = title,
            onValueChange = actions.onTitle,
            label = { Text(stringResource(R.string.identify_field_title)) },
            keyboardOptions = options,
            keyboardActions = search,
            singleLine = true,
            modifier = Modifier.fillMaxWidth().testTag(IdentifyTags.TITLE),
        )
        OutlinedTextField(
            value = author,
            onValueChange = actions.onAuthor,
            label = { Text(stringResource(R.string.identify_field_author)) },
            keyboardOptions = options,
            keyboardActions = search,
            singleLine = true,
            modifier = Modifier.fillMaxWidth().testTag(IdentifyTags.AUTHOR),
        )
        if (!state.comic) {
            OutlinedTextField(
                value = isbn,
                onValueChange = actions.onIsbn,
                label = { Text(stringResource(R.string.identify_field_isbn)) },
                keyboardOptions = options,
                keyboardActions = search,
                singleLine = true,
                modifier = Modifier.fillMaxWidth().testTag(IdentifyTags.ISBN),
            )
        }
        Button(
            onClick = actions.onSearch,
            enabled = !state.busy && !state.saving,
            modifier = Modifier.testTag(IdentifyTags.SEARCH),
        ) {
            Text(stringResource(R.string.identify_search))
        }
    }
}

@Composable
private fun CandidateRow(
    candidate: Candidate,
    enabled: Boolean,
    onClick: () -> Unit,
) {
    Column {
        Row(
            Modifier
                .fillMaxWidth()
                .clickable(enabled = enabled, onClick = onClick)
                .padding(vertical = 8.dp)
                .testTag(IdentifyTags.candidate(candidate)),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            CoverImage(candidate.coverUrl, candidate.title, Modifier.width(56.dp).aspectRatio(CoverAspect))
            Column(Modifier.weight(1f)) {
                Text(candidate.title, style = MaterialTheme.typography.titleSmall)
                candidate.subtitle?.let { Text(it, style = MaterialTheme.typography.bodySmall) }
                if (candidate.authors.isNotEmpty()) {
                    Text(candidate.authors.joinToString(", "), style = MaterialTheme.typography.bodyMedium)
                }
                Text(
                    listOfNotNull(candidate.year?.toString(), sourceName(candidate.provider)).joinToString(" · "),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        HorizontalDivider()
    }
}

/** The provider's own name; one the app does not know yet is shown as the server calls it. */
@Composable
private fun sourceName(provider: String): String =
    when (provider) {
        "openlibrary" -> stringResource(R.string.source_openlibrary)
        "googlebooks" -> stringResource(R.string.source_googlebooks)
        "hardcover" -> stringResource(R.string.source_hardcover)
        "audnexus" -> stringResource(R.string.source_audnexus)
        "anilist" -> stringResource(R.string.source_anilist)
        else -> provider
    }

/** The errors of the identify routes in words; the others as everywhere. */
@Composable
private fun identifyMessage(error: LoadError): String {
    if (error !is LoadError.Server) return error.message()
    return when (error.code) {
        "rate_limited" -> {
            val wait = (error.retryAfterSeconds ?: 60).toInt()
            pluralStringResource(R.plurals.identify_error_rate_limited, wait, wait)
        }

        "lookups_disabled" -> {
            stringResource(R.string.identify_error_lookups_disabled)
        }

        "metadata_unavailable" -> {
            stringResource(R.string.identify_error_unavailable)
        }

        "candidate_gone" -> {
            stringResource(R.string.identify_error_gone)
        }

        "not_found" -> {
            stringResource(R.string.identify_error_not_found)
        }

        "invalid_isbn" -> {
            stringResource(R.string.identify_error_isbn)
        }

        else -> {
            error.message()
        }
    }
}
