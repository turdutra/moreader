package app.moreader.ui.lang

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.data.lang.DictionaryAnswer
import app.moreader.data.lang.DictionaryEntry
import app.moreader.data.lang.DictionaryState
import app.moreader.data.lang.LanguagePack
import app.moreader.data.lang.LookupKind
import app.moreader.data.lang.LookupState
import app.moreader.data.lang.PackDownload
import app.moreader.data.lang.Translation
import app.moreader.data.lang.TranslationState
import java.util.Locale

object LookupTags {
    const val ROOT = "lookup"
    const val TRANSLATION = "lookup-translation"
    const val DICTIONARY = "lookup-dictionary"
    const val DOWNLOAD = "lookup-download"
    const val PROGRESS = "lookup-progress"
}

/** `pt` as "Portuguese" in the phone's language. */
fun languageName(code: String): String =
    Locale
        .forLanguageTag(code)
        .getDisplayLanguage(Locale.getDefault())
        .ifBlank { code }
        .replaceFirstChar { it.uppercase() }

/** What a button of the popup over a selection opened (ADR 0020): the translation, or the dictionary. */
@Composable
fun LookupContent(
    state: LookupState,
    downloads: Map<LanguagePack, PackDownload> = emptyMap(),
    onDownload: (LanguagePack) -> Unit = {},
    modifier: Modifier = Modifier,
) {
    Column(modifier.fillMaxWidth().testTag(LookupTags.ROOT).padding(vertical = 4.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        when (state.kind) {
            LookupKind.Translation -> Translated(state, downloads, onDownload)
            LookupKind.Dictionary -> Defined(state.dictionary, downloads, onDownload)
        }
    }
}

@Composable
private fun Defined(
    dictionary: DictionaryState,
    downloads: Map<LanguagePack, PackDownload>,
    onDownload: (LanguagePack) -> Unit,
) {
    Column(Modifier.testTag(LookupTags.DICTIONARY), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        when (dictionary) {
            DictionaryState.Loading -> {
                LinearProgressIndicator(Modifier.fillMaxWidth())
            }

            is DictionaryState.NoDictionary -> {
                val language = dictionary.language
                if (language == null) {
                    Hint(stringResource(R.string.lookup_no_book_language))
                } else if (dictionary.onServer == false) {
                    Hint(stringResource(R.string.lookup_no_server_dictionary, languageName(language)))
                } else {
                    Missing(
                        stringResource(R.string.lookup_no_dictionary, languageName(language)),
                        listOf(LanguagePack(LanguagePack.Kind.Dictionary, language)),
                        downloads,
                        onDownload,
                    )
                }
            }

            DictionaryState.TooLong -> {
                Hint(stringResource(R.string.lookup_too_long))
            }

            DictionaryState.NotFound -> {
                Hint(stringResource(R.string.lookup_not_found))
            }

            is DictionaryState.Found -> {
                Answer(dictionary.answer)
            }
        }
    }
}

@Composable
private fun Translated(
    state: LookupState,
    downloads: Map<LanguagePack, PackDownload>,
    onDownload: (LanguagePack) -> Unit,
) {
    Column(Modifier.testTag(LookupTags.TRANSLATION), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        when (val translation = state.translation) {
            TranslationState.Loading -> {
                LinearProgressIndicator(Modifier.fillMaxWidth())
            }

            is TranslationState.Result -> {
                when (val result = translation.translation) {
                    is Translation.Done -> {
                        Text(
                            languageName(state.target),
                            style = MaterialTheme.typography.labelSmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        Text(result.text, style = MaterialTheme.typography.titleMedium)
                    }

                    is Translation.ModelMissing -> {
                        Missing(
                            stringResource(R.string.lookup_model_missing, result.languages.joinToString { languageName(it) }),
                            result.languages.map { LanguagePack(LanguagePack.Kind.Model, it) },
                            downloads,
                            onDownload,
                        )
                    }

                    is Translation.Unsupported -> {
                        Hint(stringResource(R.string.lookup_unsupported, languageName(result.language)))
                    }

                    Translation.Unavailable -> {
                        Hint(stringResource(R.string.lookup_unavailable))
                    }

                    Translation.Failed -> {
                        Hint(stringResource(R.string.lookup_failed))
                    }
                }
            }
        }
    }
}

/** Something that only has to be downloaded: what it is, and the button or how far it is. */
@Composable
private fun Missing(
    text: String,
    packs: List<LanguagePack>,
    downloads: Map<LanguagePack, PackDownload>,
    onDownload: (LanguagePack) -> Unit,
) {
    Hint(text)
    val here = packs.mapNotNull { downloads[it] }
    val running = here.firstOrNull { !it.failed && !it.waitingForWifi }
    if (running != null) {
        val fraction = running.fraction
        val bar = Modifier.fillMaxWidth().testTag(LookupTags.PROGRESS)
        if (fraction != null) LinearProgressIndicator(progress = { fraction }, modifier = bar) else LinearProgressIndicator(bar)
        return
    }
    val failed = here.firstOrNull { it.failed }
    if (failed != null) {
        Hint(
            failed.error?.let { stringResource(R.string.languages_failed_reason, it) } ?: stringResource(R.string.languages_failed),
        )
    } else if (here.any { it.waitingForWifi }) {
        Hint(stringResource(R.string.languages_waiting_wifi))
    }
    OutlinedButton(onClick = { packs.forEach(onDownload) }, modifier = Modifier.testTag(LookupTags.DOWNLOAD)) {
        Text(stringResource(R.string.languages_download))
    }
}

@Composable
private fun Hint(text: String) {
    Text(text, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
}

@Composable
private fun Answer(answer: DictionaryAnswer) {
    // The entry of the whole selection when it has one (an idiom, a phrasal verb); otherwise the words.
    if (answer.phrase.isNotEmpty()) {
        for (entry in answer.phrase) Entry(entry)
    } else {
        for (word in answer.words) {
            if (word.entries.isEmpty()) {
                Hint(stringResource(R.string.lookup_word_not_found, word.word))
            } else {
                for (entry in word.entries.take(ENTRIES_PER_WORD)) Entry(entry)
            }
        }
    }
    Hint(answer.attribution.ifBlank { stringResource(R.string.lookup_attribution) })
}

@Composable
private fun Entry(entry: DictionaryEntry) {
    Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
        Text("${entry.word}  ·  ${entry.pos}", style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.SemiBold)
        if (entry.translations.isNotEmpty()) {
            Text(entry.translations.joinToString(), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.primary)
        }
        for ((number, sense) in entry.senses.take(SENSES_SHOWN).withIndex()) {
            Text("${number + 1}. ${sense.glosses.joinToString(": ")}", style = MaterialTheme.typography.bodySmall)
            sense.examples.firstOrNull()?.let {
                Text(
                    it,
                    style = MaterialTheme.typography.bodySmall,
                    fontStyle = FontStyle.Italic,
                    modifier = Modifier.padding(start = 12.dp),
                )
            }
        }
    }
}

private const val SENSES_SHOWN = 4
private const val ENTRIES_PER_WORD = 2
