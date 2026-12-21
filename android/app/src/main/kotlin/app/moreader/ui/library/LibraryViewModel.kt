package app.moreader.ui.library

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import androidx.paging.PagingData
import androidx.paging.cachedIn
import app.moreader.data.model.ContinueItem
import app.moreader.data.model.ItemKind
import app.moreader.data.model.WorkSummary
import app.moreader.data.phone.LocalBooks
import app.moreader.data.phone.LocalBooks.Companion.matching
import app.moreader.data.repo.LibraryRepository
import app.moreader.data.repo.MatchingWorks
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
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.emitAll
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.map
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
    /** Which view comes back after a restart. */
    private val viewStore: LibraryViewStore = VolatileViewStore(),
    /** What is on this phone, read from Room only; null when there is no account (ADR 0024). */
    private val local: LocalBooks? = null,
) : ViewModel() {
    private val _view = MutableStateFlow(viewStore.lastView())

    /** Books, series or folders. */
    val view: StateFlow<LibraryView> = _view

    /** Each view remembers its own search and chips while the app runs. */
    private val filters = MutableStateFlow<Map<LibraryView, ViewFilter>>(emptyMap())

    /** The filter of the view on screen. */
    val filter: StateFlow<ViewFilter> =
        combine(_view, filters) { view, all -> all[view] ?: ViewFilter() }
            .stateIn(viewModelScope, SharingStarted.Eagerly, ViewFilter())

    /** The filter of the books grid, whatever view is on screen. */
    private val books: Flow<ViewFilter> = filters.map { it[LibraryView.Books] ?: ViewFilter() }.distinctUntilChanged()

    /** Hidden works are listed too (ADR 0014's "Show hidden"), marked. */
    val showHidden: StateFlow<Boolean> =
        filter.map { it.showHidden }.stateIn(viewModelScope, SharingStarted.Eagerly, false)

    val hasHidden: Boolean get() = hidden != null

    /** The works the user hid, for marking them when shown. */
    val hiddenIds: StateFlow<Set<Long>> =
        (hidden?.observeHiddenIds() ?: flowOf(emptySet())).stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), emptySet())

    val hasLocal: Boolean get() = local != null

    /** The "On this phone" chip of the Books view. */
    val onPhone: StateFlow<Boolean> =
        books.map { it.onPhone }.distinctUntilChanged().stateIn(viewModelScope, SharingStarted.Eagerly, false)

    fun onPhoneChange(value: Boolean) = update { it.copy(onPhone = value) }

    /** Search and chip as the local lists use them: at once, the lists are small and in Room. */
    private val localFilter: Flow<Pair<String, ItemKind?>> =
        books.map { it.query.trim() to it.kind }.distinctUntilChanged()

    /**
     * "On this phone": the server's books with a complete download and the phone books, with the search and format chips.
     * Only collected while the chip is on, and never touches the server.
     */
    val onThisPhone: StateFlow<List<WorkSummary>> =
        combine(onPhone, books.map { it.showHidden }.distinctUntilChanged(), ::Pair)
            .flatMapLatest { (on, showHidden) ->
                if (on && local != null) {
                    combine(local.onThisPhone(showHidden), localFilter) { all, (query, kind) -> all.matching(query, kind) }
                } else {
                    flowOf(emptyList())
                }
            }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), emptyList())

    /** The phone books mixed into the Books view (not those the server's copy stands for), with the same search and chip. */
    val phoneBooks: StateFlow<List<WorkSummary>> =
        (
            local?.let { source -> combine(source.phoneBooks(), localFilter) { all, (query, kind) -> all.matching(query, kind) } }
                ?: flowOf(emptyList())
        ).stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), emptyList())

    fun onViewChange(view: LibraryView) {
        _view.value = view
        viewStore.remember(view)
    }

    private fun update(change: (ViewFilter) -> ViewFilter) {
        val view = _view.value
        filters.value = filters.value + (view to change(filters.value[view] ?: ViewFilter()))
    }

    fun onShowHiddenChange(value: Boolean) {
        update { it.copy(showHidden = value) }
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
        /** The server came back, or the user asked while it was away: load again. */
        val again: Int,
    )

    private val reachability = repository.reachability
    private val asked = MutableStateFlow(0)
    private val again: Flow<Int> = combine(reachability?.recoveries ?: flowOf(0), asked) { back, pulled -> back + pulled }

    /** "Retry": try the server at once. */
    fun retryNow() {
        reachability?.retryNow()
    }

    /** Pull to refresh: sends what waits and pulls the server's changes (silent when offline). */
    fun sync() {
        retryNow()
        if (offline.value) asked.value++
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

    private val _selectedWork = MutableStateFlow<Long?>(null)

    val query: StateFlow<String> = filter.map { it.query }.stateIn(viewModelScope, SharingStarted.Eagerly, "")
    val kind: StateFlow<ItemKind?> = filter.map { it.kind }.stateIn(viewModelScope, SharingStarted.Eagerly, null)

    /** The book open in the detail pane (tablet layout). */
    val selectedWork: StateFlow<Long?> = _selectedWork

    val offline: StateFlow<Boolean> =
        combine(repository.offline, reachability?.online ?: flowOf(true)) { cached, online -> cached || !online }
            .stateIn(viewModelScope, SharingStarted.Eagerly, false)

    /** While offline, the books that can still be opened; null when everything can (or is being tried). */
    @OptIn(ExperimentalCoroutinesApi::class)
    val onPhoneOnly: StateFlow<Set<Long>?> =
        offline
            .flatMapLatest { away ->
                when {
                    !away -> flowOf(null)

                    // A server book with a linked copy from the phone is here too.
                    local == null -> repository.onThisPhone()

                    else -> combine(repository.onThisPhone(), local.onThisPhone(true)) { a, b -> a + b.map { it.id } }
                }
            }.stateIn(viewModelScope, SharingStarted.Eagerly, null)

    /** The grid. A new search or filter swaps the whole [PagingData]; typing is debounced. */
    val works: Flow<PagingData<WorkSummary>> =
        combine(
            books.map { it.query }.distinctUntilChanged().debounce { if (it.isEmpty()) 0L else SEARCH_DEBOUNCE_MS },
            books.map { it.kind }.distinctUntilChanged(),
            books.map { it.showHidden }.distinctUntilChanged(),
            hiddenLibraries,
            combine(sent, again) { a, b -> a to b },
        ) { query, kind, showHidden, libraries, (sent, again) -> GridKey(query.trim(), kind, showHidden, libraries, sent, again) }
            .distinctUntilChanged()
            .flatMapLatest { repository.works(it.query.ifEmpty { null }, it.kind, it.showHidden, it.hiddenLibraries) }
            .cachedIn(viewModelScope)

    /**
     * The books the chips of the Series or Folders view leave: null when no chip narrows anything (everything
     * matches). Those views count and filter with it.
     */
    val matching: StateFlow<MatchingWorks?> =
        combine(_view, filters, hiddenLibraries, sent, again) { view, all, libraries, sent, again ->
            val filter = all[view] ?: ViewFilter()
            val kind = filter.kind.takeIf { view != LibraryView.Books }
            MatchKey(kind, filter.showHidden, libraries, sent, again)
        }.distinctUntilChanged()
            .flatMapLatest { key ->
                flow {
                    emit(null)
                    if (key.kind != null) {
                        emitAll(repository.matchingWorksLocalFirst(key.kind, key.showHidden, key.hiddenLibraries))
                    }
                }
            }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), null)

    private data class MatchKey(
        val kind: ItemKind?,
        val showHidden: Boolean,
        val hiddenLibraries: Set<Long>,
        val sent: Int,
        val again: Int,
    )

    /** The Continue row, without what was hidden or unticked here (also before the server knows). */
    val continueItems: StateFlow<List<ContinueItem>> =
        combine(
            repository.continueReading(),
            hidden?.observeHiddenIds() ?: flowOf(emptySet()),
            excluded,
            books.map { it.showHidden }.distinctUntilChanged(),
        ) { items, hiddenNow, excludedNow, showHidden ->
            if (showHidden) items else items.filterNot { it.workId in hiddenNow || it.workId in excludedNow }
        }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), emptyList())

    init {
        refreshContinue()
        viewModelScope.launch { reachability?.recoveries?.drop(1)?.collect { refreshContinue() } }
    }

    fun onQueryChange(value: String) = update { it.copy(query = value) }

    fun onKindChange(kind: ItemKind?) = update { it.copy(kind = kind) }

    fun select(workId: Long?) {
        _selectedWork.value = workId
    }

    /** Silent on failure: the cached row stays, and the grid shows the offline state itself. */
    fun refreshContinue() {
        viewModelScope.launch {
            try {
                repository.refreshContinue(filters.value[LibraryView.Books]?.showHidden == true)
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
