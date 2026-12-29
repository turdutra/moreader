package app.moreader.ui.identify

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.moreader.data.model.Candidate
import app.moreader.data.model.ContributorRole
import app.moreader.data.model.ItemKind
import app.moreader.data.repo.LibraryRepository
import app.moreader.data.repo.LoadError
import app.moreader.data.repo.toLoadError
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

data class IdentifyState(
    /** A comic is looked up as its series: no ISBN, and the answer goes to all its volumes (ADR 0029). */
    val comic: Boolean = false,
    val inSeries: Boolean = false,
    /** What can be picked; null before there is anything to show. */
    val candidates: List<Candidate>? = null,
    /** [candidates] come from a search made here, not from the server's own automatic match. */
    val searched: Boolean = false,
    /** One line for each provider that failed. */
    val problems: List<String> = emptyList(),
    /** Loading or searching. */
    val busy: Boolean = true,
    /** A choice is on its way to the server. */
    val saving: Boolean = false,
    val error: LoadError? = null,
    /** The candidate waiting for "Use it". */
    val confirm: Candidate? = null,
    /** "None of these" waiting for its confirmation. */
    val confirmNoMatch: Boolean = false,
    /** The book was changed: leave the screen. */
    val done: Boolean = false,
)

/**
 * "Identify" for one book (ADR 0022). The suggestions of the server's automatic match are shown first; without any it
 * searches at once with the book's title and author. Online only: nothing is queued for later.
 */
class IdentifyViewModel(
    private val repository: LibraryRepository,
    private val workId: Long,
    /** Drops the cached images at these addresses: the cover changed, its address did not. */
    private val forgetImages: (List<String>) -> Unit,
) : ViewModel() {
    // The text fields: Compose state, so that typing never lags behind a flow.
    var title by mutableStateOf("")
    var author by mutableStateOf("")
    var isbn by mutableStateOf("")

    private val _state = MutableStateFlow(IdentifyState())
    val state: StateFlow<IdentifyState> = _state

    init {
        viewModelScope.launch {
            repository.observeWork(workId).first()?.summary?.let { work ->
                val comic = ItemKind.Comic in work.kinds || repository.observeWork(workId).first()?.items.orEmpty().any {
                    it.kind == ItemKind.Comic
                }
                val series = work.series?.name
                _state.update { it.copy(comic = comic, inSeries = comic && series != null) }
                title = series?.takeIf { comic } ?: work.title
                author = work.credited(ContributorRole.Author).joinToString(", ") { it.name }
            }
            val stored =
                try {
                    repository.storedCandidates(workId)
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    _state.update { it.copy(busy = false, error = e.toLoadError()) }
                    return@launch
                }
            if (stored.isEmpty()) {
                runSearch()
            } else {
                _state.update { it.copy(candidates = stored.eachOnce(), busy = false) }
            }
        }
    }

    fun search() {
        if (_state.value.busy || _state.value.saving) return
        _state.update { it.copy(busy = true, error = null) }
        viewModelScope.launch { runSearch() }
    }

    private suspend fun runSearch() {
        try {
            val found = repository.searchCandidates(workId, title, author, isbn)
            _state.update {
                it.copy(
                    candidates = found.candidates.eachOnce(),
                    searched = true,
                    problems = found.problems.distinct(),
                    busy = false,
                    error = null,
                )
            }
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            _state.update { it.copy(busy = false, error = e.toLoadError()) }
        }
    }

    /** Several providers, and one with several editions, can name the same book: a list cannot show it twice. */
    private fun List<Candidate>.eachOnce() = distinctBy { it.provider to it.externalId }

    fun choose(candidate: Candidate) = _state.update { it.copy(confirm = candidate) }

    fun askNoMatch() = _state.update { it.copy(confirmNoMatch = true) }

    fun dismiss() = _state.update { it.copy(confirm = null, confirmNoMatch = false) }

    fun apply() {
        val candidate = _state.value.confirm ?: return
        save { forgetImages(repository.applyCandidate(workId, candidate)) }
    }

    fun noMatch() {
        if (!_state.value.confirmNoMatch) return
        save { repository.markNoMatch(workId) }
    }

    private fun save(block: suspend () -> Unit) {
        if (_state.value.saving) return
        _state.update { it.copy(confirm = null, confirmNoMatch = false, saving = true, error = null) }
        viewModelScope.launch {
            try {
                block()
                _state.update { it.copy(saving = false, done = true) }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                _state.update { it.copy(saving = false, error = e.toLoadError()) }
            }
        }
    }
}
