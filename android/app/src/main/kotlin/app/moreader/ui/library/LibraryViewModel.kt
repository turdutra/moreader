package app.moreader.ui.library

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import androidx.paging.PagingData
import androidx.paging.cachedIn
import app.moreader.data.model.ContinueItem
import app.moreader.data.model.ItemKind
import app.moreader.data.model.WorkSummary
import app.moreader.data.repo.LibraryRepository
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.FlowPreview
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.debounce
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch

@OptIn(FlowPreview::class, ExperimentalCoroutinesApi::class)
class LibraryViewModel(
    val repository: LibraryRepository,
) : ViewModel() {
    private val _query = MutableStateFlow("")
    private val _kind = MutableStateFlow<ItemKind?>(null)
    private val _selectedWork = MutableStateFlow<Long?>(null)

    val query: StateFlow<String> = _query
    val kind: StateFlow<ItemKind?> = _kind

    /** The book open in the detail pane (tablet layout). */
    val selectedWork: StateFlow<Long?> = _selectedWork

    val offline: StateFlow<Boolean> = repository.offline

    /** The grid. A new search or filter swaps the whole [PagingData]; typing is debounced. */
    val works: Flow<PagingData<WorkSummary>> =
        combine(
            _query.debounce { if (it.isEmpty()) 0L else SEARCH_DEBOUNCE_MS }.distinctUntilChanged(),
            _kind,
        ) { query, kind -> query.trim() to kind }
            .distinctUntilChanged()
            .flatMapLatest { (query, kind) -> repository.works(query.ifEmpty { null }, kind) }
            .cachedIn(viewModelScope)

    val continueItems: StateFlow<List<ContinueItem>> =
        repository
            .continueReading()
            .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), emptyList())

    init {
        refreshContinue()
    }

    fun onQueryChange(value: String) {
        _query.value = value
    }

    fun onKindChange(kind: ItemKind?) {
        _kind.value = kind
    }

    fun select(workId: Long?) {
        _selectedWork.value = workId
    }

    /** Silent on failure: the cached row stays, and the grid shows the offline state itself. */
    fun refreshContinue() {
        viewModelScope.launch {
            try {
                repository.refreshContinue()
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                // offline or signed out: nothing to add to what the UI already shows
            }
        }
    }

    private companion object {
        const val SEARCH_DEBOUNCE_MS = 300L
    }
}
