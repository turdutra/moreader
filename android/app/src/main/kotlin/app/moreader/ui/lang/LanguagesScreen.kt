package app.moreader.ui.lang

import android.text.format.Formatter
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Switch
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
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.data.lang.PackDownload
import app.moreader.i18n.AppLanguage
import app.moreader.ui.common.message

object LanguagesTags {
    const val SCREEN = "languages"
    const val TARGET = "languages-target"
    const val APP_LANGUAGE = "languages-app-language"
    const val KEEP_WORDS = "languages-keep-words"

    fun dictionary(language: String) = "languages-dictionary-$language"

    fun model(language: String) = "languages-model-$language"
}

data class LanguagesActions(
    val onBack: () -> Unit,
    val onRetry: () -> Unit,
    val onTarget: (String) -> Unit,
    val onDownloadDictionary: (String) -> Unit,
    val onDeleteDictionary: (String) -> Unit,
    val onDownloadModel: (String) -> Unit,
    val onDeleteModel: (String) -> Unit,
    /** The app's language was picked here (the account keeps it). */
    val onAppLanguage: (AppLanguage) -> Unit = {},
    val onKeepWords: (Boolean) -> Unit = {},
)

/** Download and delete dictionaries and translation models, and choose what to translate into (ADR 0007). */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun LanguagesScreen(
    state: LanguagesState,
    actions: LanguagesActions,
    modifier: Modifier = Modifier,
) {
    val context = LocalContext.current
    Scaffold(
        modifier = modifier.testTag(LanguagesTags.SCREEN),
        containerColor = MaterialTheme.colorScheme.background,
        topBar = {
            TopAppBar(
                title = { Text(stringResource(R.string.languages_title)) },
                navigationIcon = {
                    IconButton(onClick = actions.onBack) {
                        Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = stringResource(R.string.back))
                    }
                },
            )
        },
    ) { padding ->
        LazyColumn(Modifier.padding(padding).fillMaxSize()) {
            item { AppLanguageRow(actions.onAppLanguage) }
            // The dictionaries first: the list of translation models is long and would bury them.
            item { Heading(stringResource(R.string.language_lookup_title)) }
            item { Note(stringResource(R.string.language_lookup_hint)) }
            state.keepWords?.let { keep ->
                item {
                    Row(
                        Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 4.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(stringResource(R.string.languages_keep_words), Modifier.weight(1f))
                        Switch(keep, actions.onKeepWords, Modifier.testTag(LanguagesTags.KEEP_WORDS))
                    }
                }
            }
            if (state.loading) {
                item { Box(Modifier.fillMaxWidth().padding(16.dp), Alignment.Center) { CircularProgressIndicator() } }
            }
            state.error?.let { error ->
                item {
                    Column(Modifier.padding(horizontal = 16.dp)) {
                        Text(error.message(), style = MaterialTheme.typography.bodySmall)
                        TextButton(onClick = actions.onRetry) { Text(stringResource(R.string.retry)) }
                    }
                }
            }
            if (!state.loading && state.error == null && state.dictionaries.isEmpty()) {
                item { Note(stringResource(R.string.languages_no_dictionaries)) }
            }
            items(state.dictionaries, key = { "dictionary-${it.language}" }) { row ->
                val bytes = row.installedBytes ?: row.serverBytes
                val wanted = if (row.onAccount && row.installedBytes == null) stringResource(R.string.languages_on_account) else null
                PackRow(
                    name = languageName(row.language),
                    detail = listOfNotNull(bytes?.let { Formatter.formatShortFileSize(context, it) }, wanted)
                        .joinToString(" · ")
                        .ifEmpty { null },
                    installed = row.installedBytes != null,
                    download = row.download,
                    // Downloading again fetches only a rebuilt file (the server's ETag).
                    updatable = row.installedBytes != null && row.serverBytes != null,
                    onDownload = { actions.onDownloadDictionary(row.language) },
                    onDelete = { actions.onDeleteDictionary(row.language) },
                    modifier = Modifier.testTag(LanguagesTags.dictionary(row.language)),
                )
            }
            item { Heading(stringResource(R.string.language_translate_title)) }
            item { Note(stringResource(R.string.language_translate_hint)) }
            item { TargetRow(state, actions.onTarget) }
            if (!state.translationAvailable) {
                item { Note(stringResource(R.string.lookup_unavailable)) }
            } else {
                item { Note(stringResource(R.string.languages_models_note)) }
            }
            items(state.models, key = { "model-${it.language}" }) { row ->
                val builtIn = row.language == "en"
                PackRow(
                    name = languageName(row.language),
                    detail = if (builtIn) stringResource(R.string.languages_built_in) else null,
                    installed = row.downloaded,
                    download = row.download,
                    updatable = false,
                    onDownload = { actions.onDownloadModel(row.language) },
                    onDelete = if (builtIn) null else ({ actions.onDeleteModel(row.language) }),
                    modifier = Modifier.testTag(LanguagesTags.model(row.language)),
                )
            }
        }
    }
}

@Composable
private fun TargetRow(
    state: LanguagesState,
    onTarget: (String) -> Unit,
) {
    var open by remember { mutableStateOf(false) }
    Row(
        Modifier.fillMaxWidth().padding(16.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(stringResource(R.string.languages_translate_into), Modifier.weight(1f))
        Box {
            OutlinedButton(onClick = { open = true }, modifier = Modifier.testTag(LanguagesTags.TARGET)) {
                Text(if (state.target.isEmpty()) "…" else languageName(state.target))
            }
            DropdownMenu(open, onDismissRequest = { open = false }, modifier = Modifier.heightIn(max = 360.dp)) {
                for (language in state.targets) {
                    DropdownMenuItem(
                        text = { Text(languageName(language)) },
                        onClick = {
                            open = false
                            onTarget(language)
                        },
                    )
                }
            }
        }
    }
}

@Composable
private fun Heading(text: String) {
    HorizontalDivider()
    Text(text, Modifier.padding(16.dp), style = MaterialTheme.typography.titleMedium)
}

@Composable
private fun Note(text: String) {
    Text(
        text,
        Modifier.padding(horizontal = 16.dp, vertical = 4.dp),
        style = MaterialTheme.typography.bodySmall,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
    )
}

@Composable
private fun PackRow(
    name: String,
    detail: String?,
    installed: Boolean,
    download: PackDownload?,
    updatable: Boolean,
    onDownload: () -> Unit,
    onDelete: (() -> Unit)?,
    modifier: Modifier = Modifier,
) {
    val running = download != null && !download.failed && !download.waitingForWifi
    Column(modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 6.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text(name, style = MaterialTheme.typography.bodyLarge)
                val status =
                    when {
                        download?.failed == true -> {
                            download.error?.let { stringResource(R.string.languages_failed_reason, it) }
                                ?: stringResource(R.string.languages_failed)
                        }

                        download?.waitingForWifi == true -> {
                            stringResource(R.string.languages_waiting_wifi)
                        }

                        installed -> {
                            listOfNotNull(stringResource(R.string.languages_downloaded), detail).joinToString(" · ")
                        }

                        else -> {
                            detail
                        }
                    }
                status?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant) }
            }
            if (!running) {
                if (!installed) {
                    TextButton(onClick = onDownload) { Text(stringResource(R.string.languages_download)) }
                } else {
                    if (updatable) TextButton(onClick = onDownload) { Text(stringResource(R.string.languages_update)) }
                    if (onDelete != null) TextButton(onClick = onDelete) { Text(stringResource(R.string.languages_delete)) }
                }
            }
        }
        if (running) {
            val fraction = download?.fraction
            if (fraction != null) {
                LinearProgressIndicator(progress = { fraction }, modifier = Modifier.fillMaxWidth())
            } else {
                LinearProgressIndicator(Modifier.fillMaxWidth())
            }
        }
    }
}
