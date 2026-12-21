package app.moreader.ui.library

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import androidx.paging.PagingData
import androidx.paging.cachedIn
import app.moreader.data.model.ContinueItem
import app.moreader.data.model.ItemKind
import app.moreader.data.model.WorkSummary
import app.moreader.data.repo.LibraryRepository
import app.moreader.data.sync.HiddenRepository
import app.moreader.data.sync.LibraryVisibilityRepository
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
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch

@OptIn(FlowPreview::class, ExperimentalCoroutinesApi::class)
class LibraryViewModel(
    val repository: LibraryRepository,
    private val hidden: HiddenRepository? = null,
    /** Pulls the server's changes (pull to refresh); null when there is no account. */
    private val syncNow: (suspend () -> Unit)? = null,
    /** The libraries the user unticked; null when there is no account. */
    visibility: LibraryVisibilityRepository? = null,
) : ViewModel() {
    private val _showHidden = MutableStateFlow(false)

    /** Hidden works are listed too (ADR 0014's "Show hidden"), marked. */
    val showHidden: StateFlow<Boolean> = _showHidden

    val hasHidden: Boolean get() = hidden != null

    /** The works the user hid, for marking them when shown. */
    val hiddenIds: StateFlow<Set<Long>> =
        (hidden?.observeHiddenIds() ?: flowOf(emptySet())).stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), emptySet())

    fun onShowHiddenChange(value: Boolean) {
        _showHidden.value = value
        refreshContinue()
    }

    /** Works only in unticked libraries. */
    private val excluded: Flow<Set<Long>> = visibility?.observeExcludedWorkIds() ?: flowOf(emptySet())

    /** The grid is keyed by these, not by [excluded]: that set grows as pages are cached, and would restart the list. */
    private val hiddenLibraries: Flow<Set<Long>> = visibility?.observeHiddenLibraryIds() ?: flowOf(emptySet())

    /** A new choice reached the server: what it listed before is stale. */
    private val sent: Flow<Int> = visibility?.sent ?: flowOf(0)

    private data class GridKey(
        val query: String,
        val kind: ItemKind?,
        val showHidden: Boolean,
        val hiddenLibraries: Set<Long>,
        val sent: Int,
    )

    /** Pull to refresh: sends what waits and pulls the server's changes (silent when offline). */
    fun sync() {
        val run = syncNow ?: return
        viewModelScope.launch {
            try {
                run()
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                // offline or signed out: the screen already says so
            }
        }
    }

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
            _showHidden,
            hiddenLibraries,
            sent,
        ) { query, kind, showHidden, libraries, sent -> GridKey(query.trim(), kind, showHidden, libraries, sent) }
            .distinctUntilChanged()
            .flatMapLatest { repository.works(it.query.ifEmpty { null }, it.kind, it.showHidden, it.hiddenLibraries) }
            .cachedIn(viewModelScope)

    /** The Continue row, without what was hidden or unticked here (also before the server knows). */
    val continueItems: StateFlow<List<ContinueItem>> =
        combine(
            repository.continueReading(),
            hidden?.observeHiddenIds() ?: flowOf(emptySet()),
            excluded,
            _showHidden,
        ) { items, hiddenNow, excludedNow, showHidden ->
            if (showHidden) items else items.filterNot { it.workId in hiddenNow || it.workId in excludedNow }
        }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), emptyList())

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
                repository.refreshContinue(_showHidden.value)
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
