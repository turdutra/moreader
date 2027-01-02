package app.moreader.ui.journal

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.moreader.data.api.WordDto
import app.moreader.data.repo.LoadError
import app.moreader.data.repo.toLoadError
import app.moreader.data.words.WordRepository
import app.moreader.ui.annotations.ExportState
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

data class WordsState(
    val query: String = "",
    /** Null: all. */
    val known: Boolean? = null,
    val words: List<WordDto> = emptyList(),
    val total: Long = 0,
    val loading: Boolean = true,
    /** The list is the last one the server gave. */
    val offline: Boolean = false,
    val error: LoadError? = null,
)

private const val TYPING_MS = 300L

/** The Journal's "Words" (ADR 0039). */
class WordsViewModel(
    private val words: WordRepository,
) : ViewModel() {
    private val _state = MutableStateFlow(WordsState())
    val state: StateFlow<WordsState> = _state.asStateFlow()

    private val _export = MutableStateFlow<ExportState>(ExportState.Idle)
    val export: StateFlow<ExportState> = _export.asStateFlow()

    private var loading: Job? = null

    init {
        load()
    }

    fun search(query: String) {
        _state.update { it.copy(query = query) }
        load(wait = TYPING_MS)
    }

    fun filter(known: Boolean?) {
        _state.update { it.copy(known = known) }
        load()
    }

    fun load(
        wait: Long = 0,
        more: Boolean = false,
    ) {
        loading?.cancel()
        loading =
            viewModelScope.launch {
                delay(wait)
                val asked = _state.value
                _state.update { it.copy(loading = true, error = null) }
                try {
                    val page = words.list(asked.query, asked.known, if (more) asked.words.size else 0)
                    _state.update {
                        it.copy(
                            // Two rows with one id end the app.
                            words = ((if (more) it.words else emptyList()) + page.items).distinctBy(WordDto::id),
                            total = page.total,
                            offline = page.offline,
                            loading = false,
                        )
                    }
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    _state.update { it.copy(loading = false, error = e.toLoadError(), words = if (more) it.words else emptyList()) }
                }
            }
    }

    fun setKnown(
        word: WordDto,
        known: Boolean,
    ) {
        _state.update { now -> now.copy(words = now.words.map { if (it.id == word.id) it.copy(known = known) else it }) }
        viewModelScope.launch { words.setKnown(word, known) }
    }

    fun delete(word: WordDto) {
        _state.update { now -> now.copy(words = now.words.filterNot { it.id == word.id }, total = now.total - 1) }
        viewModelScope.launch { words.delete(word) }
    }

    /** [format] is `csv` or `anki`. */
    fun export(format: String) {
        if (_export.value == ExportState.Working) return
        _export.value = ExportState.Working
        viewModelScope.launch {
            _export.value =
                try {
                    ExportState.Ready(words.export(format))
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    ExportState.Failed(e.toLoadError())
                }
        }
    }

    fun dismissExport() {
        _export.value = ExportState.Idle
    }
}
