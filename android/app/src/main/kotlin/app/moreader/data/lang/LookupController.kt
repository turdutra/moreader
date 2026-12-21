package app.moreader.data.lang

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** The dictionary half of the popup. */
sealed interface DictionaryState {
    data object Loading : DictionaryState

    /** No dictionary of this language is on the device (null: the book does not say its language). */
    data class NoDictionary(
        val language: String?,
    ) : DictionaryState

    /** The selection is too long to be an entry; it is still translated. */
    data object TooLong : DictionaryState

    data object NotFound : DictionaryState

    data class Found(
        val answer: DictionaryAnswer,
    ) : DictionaryState
}

/** The translation half of the popup. */
sealed interface TranslationState {
    data object Loading : TranslationState

    /** The book is in the language translated into (or does not say its language): nothing to translate. */
    data object None : TranslationState

    data class Result(
        val translation: Translation,
    ) : TranslationState
}

data class LookupState(
    /** The selection the rest is about. */
    val text: String = "",
    val source: String? = null,
    val target: String = "",
    val dictionary: DictionaryState = DictionaryState.Loading,
    val translation: TranslationState = TranslationState.Loading,
)

/**
 * The popup over a selection (ADR 0007): the dictionary entry or entries and a translation of exactly the selection.
 * [show] is called each time the selection changes, also while the handles are dragged: it waits until the selection
 * rests for [debounceMs] and drops the work for an older one.
 */
class LookupController(
    private val scope: CoroutineScope,
    private val dictionary: Dictionary,
    private val translator: Translator,
    /** The language to translate into, as the user chose it. */
    private val target: suspend () -> String,
    private val debounceMs: Long = DEBOUNCE_MS,
) {
    private val _state = MutableStateFlow(LookupState())
    val state: StateFlow<LookupState> = _state.asStateFlow()
    private var job: Job? = null
    private var asked: Pair<String, String?>? = null

    /** [language] is the book's (`en`, `en-GB`), or null when it does not say. */
    fun show(
        text: String,
        language: String?,
    ) {
        val wanted = text.trim() to language
        if (wanted == asked) return
        asked = wanted
        job?.cancel()
        val (selection, tag) = wanted
        _state.value = LookupState(text = selection, source = primaryLanguage(tag), target = _state.value.target)
        job =
            scope.launch {
                delay(debounceMs)
                val source = primaryLanguage(tag)
                val into = primaryLanguage(target()) ?: "en"
                _state.update { it.copy(target = into) }
                // Each half appears as soon as it is ready: the dictionary does not wait for the translation.
                coroutineScope {
                    launch {
                        val found = lookUp(selection, source, into)
                        _state.update { it.copy(dictionary = found) }
                    }
                    launch {
                        val translated = translate(selection, source, into)
                        _state.update { it.copy(translation = translated) }
                    }
                }
            }
    }

    /** The popup closed: the next [show] asks again, even for the same words. */
    fun forget() {
        job?.cancel()
        asked = null
    }

    private suspend fun lookUp(
        text: String,
        source: String?,
        into: String,
    ): DictionaryState {
        if (source == null) return DictionaryState.NoDictionary(null)
        val query = LookupQuery.parse(text) ?: return DictionaryState.TooLong
        return try {
            val answer = dictionary.lookup(source, query, into.takeIf { it != source })
            when {
                answer == null -> DictionaryState.NoDictionary(source)
                answer.isEmpty -> DictionaryState.NotFound
                else -> DictionaryState.Found(answer)
            }
        } catch (e: CancellationException) {
            throw e
        } catch (_: Exception) {
            DictionaryState.NotFound
        }
    }

    private suspend fun translate(
        text: String,
        source: String?,
        into: String,
    ): TranslationState =
        when {
            !translator.available -> TranslationState.Result(Translation.Unavailable)
            source == null || source == into || text.isEmpty() -> TranslationState.None
            else -> TranslationState.Result(translator.translate(text, source, into))
        }

    companion object {
        const val DEBOUNCE_MS = 300L
    }
}
