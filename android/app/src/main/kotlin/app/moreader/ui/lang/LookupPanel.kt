package app.moreader.ui.lang

import android.content.res.Configuration
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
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
    // TalkBack is told what came of the button: this container stays while what is in it changes.
    val said = spoken(state, downloads)
    Column(
        modifier.fillMaxWidth().testTag(LookupTags.ROOT).padding(vertical = 4.dp).semantics {
            liveRegion = LiveRegionMode.Polite
            contentDescription = said
        },
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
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
                if (dictionary.onServer == false) {
                    Hint(noDictionaryText(dictionary))
                } else {
                    Missing(noDictionaryText(dictionary), listOf(dictionary.pack()), downloads, onDownload)
                }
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
                        Missing(modelMissingText(result), result.packs(), downloads, onDownload)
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
    val here = packs.mapNotNull { downloads[it] }
    val running = here.firstOrNull { !it.failed && !it.waitingForWifi }
    if (running != null) {
        val fraction = running.fraction
        val bar = Modifier.fillMaxWidth().testTag(LookupTags.PROGRESS)
        if (fraction != null) LinearProgressIndicator(progress = { fraction }, modifier = bar) else LinearProgressIndicator(bar)
        return
    }
    val problem = problem(here)
    val button: @Composable () -> Unit = {
        OutlinedButton(onClick = { packs.forEach(onDownload) }, modifier = Modifier.testTag(LookupTags.DOWNLOAD)) {
            Text(stringResource(R.string.languages_download))
        }
    }
    // Lying down there is little height: the button goes beside the text, in view without scrolling.
    if (LocalConfiguration.current.orientation == Configuration.ORIENTATION_LANDSCAPE) {
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Hint(text)
                problem?.let { Hint(it) }
            }
            button()
        }
    } else {
        Hint(text)
        problem?.let { Hint(it) }
        button()
    }
}

/** Why the download did not happen, when it was tried. */
@Composable
private fun problem(here: List<PackDownload>): String? {
    val failed = here.firstOrNull { it.failed }
    return if (failed != null) {
        failed.error?.let { stringResource(R.string.languages_failed_reason, it) } ?: stringResource(R.string.languages_failed)
    } else if (here.any { it.waitingForWifi }) {
        stringResource(R.string.languages_waiting_wifi)
    } else {
        null
    }
}

private fun DictionaryState.NoDictionary.pack() = LanguagePack(LanguagePack.Kind.Dictionary, language)

private fun Translation.ModelMissing.packs() = languages.map { LanguagePack(LanguagePack.Kind.Model, it) }

@Composable
private fun noDictionaryText(state: DictionaryState.NoDictionary): String =
    stringResource(
        if (state.onServer == false) R.string.lookup_no_server_dictionary else R.string.lookup_no_dictionary,
        languageName(state.language),
    )

@Composable
private fun modelMissingText(missing: Translation.ModelMissing): String =
    stringResource(R.string.lookup_model_missing, missing.languages.joinToString { languageName(it) })

/** The panel in one line: loading, the result or what is in the way. */
@Composable
private fun spoken(
    state: LookupState,
    downloads: Map<LanguagePack, PackDownload>,
): String {
    val loading = stringResource(R.string.loading)

    @Composable
    fun withProblem(
        text: String,
        packs: List<LanguagePack>,
    ) = listOfNotNull(text, problem(packs.mapNotNull { downloads[it] })).joinToString(" ")

    return when (state.kind) {
        LookupKind.Dictionary -> {
            when (val dictionary = state.dictionary) {
                DictionaryState.Loading -> loading
                is DictionaryState.NoDictionary -> withProblem(noDictionaryText(dictionary), listOf(dictionary.pack()))
                DictionaryState.NotFound -> stringResource(R.string.lookup_not_found)
                is DictionaryState.Found -> headline(dictionary.answer)
            }
        }

        LookupKind.Translation -> {
            when (val result = (state.translation as? TranslationState.Result)?.translation) {
                null -> loading
                is Translation.Done -> result.text
                is Translation.ModelMissing -> withProblem(modelMissingText(result), result.packs())
                is Translation.Unsupported -> stringResource(R.string.lookup_unsupported, languageName(result.language))
                Translation.Unavailable -> stringResource(R.string.lookup_unavailable)
                Translation.Failed -> stringResource(R.string.lookup_failed)
            }
        }
    }
}

/** The first entry of the answer and its first meaning; the rest is read by moving through it. */
@Composable
private fun headline(answer: DictionaryAnswer): String {
    val entry = answer.phrase.firstOrNull() ?: answer.words.firstNotNullOfOrNull { it.entries.firstOrNull() }
    if (entry == null) return stringResource(R.string.lookup_not_found)
    val meaning = entry.translations.joinToString().ifEmpty {
        entry.senses
            .firstOrNull()
            ?.glosses
            ?.joinToString(": ")
            .orEmpty()
    }
    return "${entry.word}: $meaning"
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
