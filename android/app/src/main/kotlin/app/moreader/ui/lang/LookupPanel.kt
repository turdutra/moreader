package app.moreader.ui.lang

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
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
import app.moreader.data.lang.LookupState
import app.moreader.data.lang.Translation
import app.moreader.data.lang.TranslationState
import java.util.Locale

object LookupTags {
    const val ROOT = "lookup"
    const val TRANSLATION = "lookup-translation"
    const val DICTIONARY = "lookup-dictionary"
}

/** `pt` as "Portuguese" in the phone's language. */
fun languageName(code: String): String =
    Locale
        .forLanguageTag(code)
        .getDisplayLanguage(Locale.getDefault())
        .ifBlank { code }
        .replaceFirstChar { it.uppercase() }

/** The content of the popup over a selection (ADR 0007): its translation, then the dictionary. */
@Composable
fun LookupContent(
    state: LookupState,
    modifier: Modifier = Modifier,
) {
    Column(modifier.fillMaxWidth().testTag(LookupTags.ROOT).padding(vertical = 4.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Translated(state)
        HorizontalDivider()
        Column(Modifier.testTag(LookupTags.DICTIONARY), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            when (val dictionary = state.dictionary) {
                DictionaryState.Loading -> {
                    LinearProgressIndicator(Modifier.fillMaxWidth())
                }

                is DictionaryState.NoDictionary -> {
                    val language = dictionary.language
                    Hint(
                        if (language == null) {
                            stringResource(R.string.lookup_no_book_language)
                        } else {
                            stringResource(R.string.lookup_no_dictionary, languageName(language))
                        },
                    )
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
}

@Composable
private fun Translated(state: LookupState) {
    Column(Modifier.testTag(LookupTags.TRANSLATION)) {
        when (val translation = state.translation) {
            TranslationState.Loading -> {
                LinearProgressIndicator(Modifier.fillMaxWidth())
            }

            TranslationState.None -> {
                Hint(stringResource(R.string.lookup_no_translation_needed))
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
                        Hint(stringResource(R.string.lookup_model_missing, result.languages.joinToString { languageName(it) }))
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
