package app.moreader.data.lang

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

/** The two things the popup over a selection does: what a word means, and the selection in the user's language. */
enum class LookupKind { Dictionary, Translation }

/** What "Look up" shows. */
sealed interface DictionaryState {
    data object Loading : DictionaryState

    /**
     * No dictionary of this language is on the device. [onServer] is
     * whether the server has one to download, null when it could not be asked.
     */
    data class NoDictionary(
        val language: String,
        val onServer: Boolean? = null,
    ) : DictionaryState

    data object NotFound : DictionaryState

    data class Found(
        val answer: DictionaryAnswer,
    ) : DictionaryState
}

/** What "Translate" shows. */
sealed interface TranslationState {
    data object Loading : TranslationState

    data class Result(
        val translation: Translation,
    ) : TranslationState
}

data class LookupState(
    val kind: LookupKind = LookupKind.Dictionary,
    /** The selection the rest is about. */
    val text: String = "",
    val source: String? = null,
    val target: String = "",
    val dictionary: DictionaryState = DictionaryState.Loading,
    val translation: TranslationState = TranslationState.Loading,
)

/**
 * The panel a button of the popup over a selection opens (ADR 0020): the dictionary entry or entries, or a
 * translation of exactly the selection (ADR 0007). Nothing is asked before [show], and only what was asked for.
 * When a dictionary or a model is missing, the answer is asked again once a download has [finished].
 */
class LookupController(
    private val scope: CoroutineScope,
    private val dictionary: Dictionary,
    private val translator: Translator,
    /** The language to translate into, as the user chose it. */
    private val target: suspend () -> String,
    /** Counts the downloads of dictionaries and models that have arrived. */
    private val finished: StateFlow<Int> = MutableStateFlow(0),
    /** The languages the server has a dictionary of; null when it cannot say. */
    private val serverDictionaries: suspend () -> Set<String>? = { null },
) {
    private val _state = MutableStateFlow(LookupState())
    val state: StateFlow<LookupState> = _state.asStateFlow()
    private var job: Job? = null
    private var asked: Triple<LookupKind, String, String?>? = null

    /** [language] is the book's (`en`, `en-GB`), or null when it does not say. */
    fun show(
        kind: LookupKind,
        text: String,
        language: String?,
    ) {
        val wanted = Triple(kind, text.trim(), language)
        if (wanted == asked) return
        asked = wanted
        job?.cancel()
        val selection = wanted.second
        val source = primaryLanguage(language)
        _state.value = LookupState(kind, selection, source)
        job =
            scope.launch {
                val into = primaryLanguage(target()) ?: "en"
                _state.update { it.copy(target = into) }
                while (true) {
                    val seen = finished.value
                    val missing =
                        when (kind) {
                            LookupKind.Dictionary -> {
                                val found = lookUp(selection, source, into)
                                // A late answer is dropped, also from something that did not stop when cancelled.
                                ensureActive()
                                _state.update { it.copy(dictionary = found) }
                                found is DictionaryState.NoDictionary && found.onServer != false
                            }

                            LookupKind.Translation -> {
                                val translated = translate(selection, source, into)
                                ensureActive()
                                _state.update { it.copy(translation = TranslationState.Result(translated)) }
                                translated is Translation.ModelMissing
                            }
                        }
                    if (!missing) break
                    finished.first { it != seen }
                    // The download is done: the answer is on its way, so no "model needed" and no second "Download".
                    _state.update {
                        when (kind) {
                            LookupKind.Dictionary -> it.copy(dictionary = DictionaryState.Loading)
                            LookupKind.Translation -> it.copy(translation = TranslationState.Loading)
                        }
                    }
                }
            }
    }

    /** The panel closed: the next [show] asks again, even for the same words. */
    fun forget() {
        job?.cancel()
        asked = null
    }

    private suspend fun lookUp(
        text: String,
        source: String?,
        into: String,
    ): DictionaryState {
        // A book that does not say its language is taken for English, as on the web.
        val from = source ?: "en"
        val query = LookupQuery.parse(text) ?: return DictionaryState.NotFound
        return try {
            val answer = dictionary.lookup(from, query, into.takeIf { it != from })
            when {
                answer == null -> DictionaryState.NoDictionary(from, onServer(from))
                answer.isEmpty -> DictionaryState.NotFound
                else -> DictionaryState.Found(answer)
            }
        } catch (e: CancellationException) {
            throw e
        } catch (_: Exception) {
            DictionaryState.NotFound
        }
    }

    private suspend fun onServer(language: String): Boolean? =
        try {
            withTimeoutOrNull(SERVER_WAIT_MS) { serverDictionaries()?.contains(language) }
        } catch (e: CancellationException) {
            throw e
        } catch (_: Exception) {
            null
        }

    private suspend fun translate(
        text: String,
        source: String?,
        into: String,
    ): Translation =
        when {
            !translator.available -> Translation.Unavailable
            source == null || source == into || text.isEmpty() -> Translation.Done(text)
            else -> translator.translate(text, source, into)
        }

    private companion object {
        const val SERVER_WAIT_MS = 5_000L
    }
}
