package app.moreader.ui.library

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import androidx.paging.PagingData
import androidx.paging.cachedIn
import androidx.paging.filter
import app.moreader.data.library.FilterOptions
import app.moreader.data.library.LibraryFilter
import app.moreader.data.library.LibraryFilters
import app.moreader.data.library.LibrarySort
import app.moreader.data.library.SeriesSort
import app.moreader.data.library.SeriesSortKey
import app.moreader.data.library.SortKey
import app.moreader.data.model.ContinueItem
import app.moreader.data.model.WorkSummary
import app.moreader.data.phone.LocalBooks
import app.moreader.data.phone.LocalBooks.Companion.matching
import app.moreader.data.repo.LibraryRepository
import app.moreader.data.repo.MatchingWorks
import app.moreader.data.repo.PhoneCopies
import app.moreader.data.sync.HiddenRepository
import app.moreader.data.sync.LibraryVisibilityRepository
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.FlowPreview
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.debounce
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.emitAll
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.mapLatest
import kotlinx.coroutines.flow.onCompletion
import kotlinx.coroutines.flow.onStart
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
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
    /** The account's default filter and what there is to filter by; null when there is no account. */
    private val filters: LibraryFilters? = null,
    /** Whose choices this device keeps: "server:user". */
    private val account: String = "",
) : ViewModel() {
    private val _view = MutableStateFlow(viewStore.lastView())

    /** Books, series or folders. */
    val view: StateFlow<LibraryView> = _view

    /** Each view remembers its own search while the app runs; the filter is the same in all three. */
    private val queries = MutableStateFlow<Map<LibraryView, String>>(emptyMap())

    val query: StateFlow<String> =
        combine(_view, queries) { view, all -> all[view].orEmpty() }.stateIn(viewModelScope, SharingStarted.Eagerly, "")

    private val onPhoneDefault = MutableStateFlow(viewStore.onPhoneByDefault(account))

    private val defaultFilter: Flow<LibraryFilter> =
        combine(filters?.saved ?: flowOf(LibraryFilter.NONE), onPhoneDefault) { saved, onPhone ->
            saved.copy(onPhone = onPhone && local != null)
        }.distinctUntilChanged()

    /** Applied in this run of the app; null: the default, also when it changes (another device's "Make default"). */
    private val applied = MutableStateFlow<LibraryFilter?>(null)

    /** Null until the stored default was read, so that no unfiltered list flashes past. */
    private val active: StateFlow<LibraryFilter?> =
        combine(applied, defaultFilter) { chosen, default -> chosen ?: default }
            .stateIn(viewModelScope, SharingStarted.Eagerly, null)

    /** The filter in force, for all three views. */
    val filter: StateFlow<LibraryFilter> =
        active.map { it ?: LibraryFilter.NONE }.stateIn(viewModelScope, SharingStarted.Eagerly, LibraryFilter.NONE)

    /** Whether what is in force differs from the default: "Back to default" is offered. */
    val changed: StateFlow<Boolean> =
        combine(applied, defaultFilter) { chosen, default -> chosen != null && chosen != default }
            .stateIn(viewModelScope, SharingStarted.Eagerly, false)

    val options: StateFlow<FilterOptions> =
        (filters?.options ?: flowOf(FilterOptions()))
            .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), FilterOptions())

    /** When the filter sheet opens: asks for the genres and libraries there are now. */
    fun refreshOptions() {
        val source = filters ?: return
        viewModelScope.launch { source.refresh() }
    }

    /** "Apply": until the app is closed. */
    fun applyFilter(filter: LibraryFilter) {
        val before = this.filter.value
        applied.value = filter
        if (filter.showHidden != before.showHidden) refreshContinue()
    }

    /** "Make default": applies it, keeps it in the account; "On this phone" stays on this device. */
    fun makeDefault(filter: LibraryFilter) {
        applyFilter(filter)
        setDefaultFilter(filter)
    }

    /** A genre tapped on a book page: the books of that genre, applied like a choice in the sheet. */
    fun showGenre(slug: String) {
        onViewChange(LibraryView.Books)
        queries.value = queries.value - LibraryView.Books
        applyFilter(LibraryFilter(genres = setOf(slug), showHidden = filter.value.showHidden))
    }

    fun clearFilter() = applyFilter(LibraryFilter.NONE)

    fun backToDefault() {
        applied.value = null
        refreshContinue()
    }

    /** The offline line's "Show only books on this phone": turns that on, leaving the default as it is. */
    fun showOnPhone() = applyFilter(filter.value.copy(onPhone = true))

    private val defaultSortFlow: Flow<LibrarySort> = filters?.savedSort ?: flowOf(LibrarySort.DEFAULT)

    /** The account's default sort. */
    val defaultSort: StateFlow<LibrarySort> =
        defaultSortFlow.stateIn(viewModelScope, SharingStarted.Eagerly, LibrarySort.DEFAULT)

    /** The account's default filter, with this device's "On this phone". */
    val savedFilter: StateFlow<LibraryFilter> =
        defaultFilter.stateIn(viewModelScope, SharingStarted.Eagerly, LibraryFilter.NONE)

    /** Chosen in this run of the app; null: the default. */
    private val appliedSort = MutableStateFlow<LibrarySort?>(null)

    /** Null until the stored default was read, so that no list in the wrong order flashes past. */
    private val activeSort: StateFlow<LibrarySort?> =
        combine(appliedSort, defaultSortFlow) { chosen, default -> chosen ?: default }
            .stateIn(viewModelScope, SharingStarted.Eagerly, null)

    val sort: StateFlow<LibrarySort> =
        activeSort.map { it ?: LibrarySort.DEFAULT }.stateIn(viewModelScope, SharingStarted.Eagerly, LibrarySort.DEFAULT)

    private val appliedSeriesSort = MutableStateFlow<SeriesSort?>(null)

    val seriesSort: StateFlow<SeriesSort> =
        combine(appliedSeriesSort, defaultSortFlow) { chosen, default -> chosen ?: SeriesSort.of(default) }
            .stateIn(viewModelScope, SharingStarted.Eagerly, SeriesSort())

    /** A choice in the Sort menu: the active one again turns it around. */
    fun chooseSort(key: SortKey) {
        appliedSort.value = sort.value.choose(key)
    }

    fun chooseSeriesSort(key: SeriesSortKey) {
        appliedSeriesSort.value = seriesSort.value.choose(key)
    }

    /** "Use as default" at the foot of the Sort menu. */
    fun useSortAsDefault() = setDefaultSort(sort.value)

    /** Also what the settings screen chooses; what is on screen follows unless the menu chose something else. */
    fun setDefaultSort(sort: LibrarySort) {
        val source = filters ?: return
        viewModelScope.launch { source.saveSort(sort) }
    }

    /** From the settings screen: keeps a default without applying it over what was chosen in this run. */
    fun setDefaultFilter(filter: LibraryFilter) {
        viewStore.setOnPhoneByDefault(account, filter.onPhone)
        onPhoneDefault.value = filter.onPhone
        val source = filters ?: return
        viewModelScope.launch { source.save(filter) }
    }

    /** The works the user hid, for marking them when shown. */
    val hiddenIds: StateFlow<Set<Long>> =
        (hidden?.observeHiddenIds() ?: flowOf(emptySet())).stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), emptySet())

    val hasHidden: Boolean get() = hidden != null

    val hasLocal: Boolean get() = local != null

    private val showHidden: Flow<Boolean> = active.filterNotNull().map { it.showHidden }.distinctUntilChanged()

    private val bookQuery: Flow<String> = queries.map { it[LibraryView.Books].orEmpty() }.distinctUntilChanged()

    /** Search and filter as the local lists use them: at once, the lists are small and in Room. */
    private val localFilter: Flow<Pair<String, LibraryFilter>> =
        combine(bookQuery.map { it.trim() }, active.filterNotNull(), ::Pair).distinctUntilChanged()

    /**
     * "On this phone": the server's books with a complete download and the phone books, with the search and the filter.
     * Only collected while that is on, and never touches the server.
     */
    val onThisPhone: StateFlow<List<WorkSummary>> =
        combine(active.filterNotNull().map { it.onPhone }.distinctUntilChanged(), showHidden, ::Pair)
            .flatMapLatest { (on, hiddenToo) ->
                if (on && local != null) {
                    combine(local.onThisPhone(hiddenToo), localFilter, sort) { all, (query, filter), order ->
                        all.matching(query, filter).sortedBy(order)
                    }
                } else {
                    flowOf(emptyList())
                }
            }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), emptyList())

    /** The phone books mixed into the Books view (not those the server's copy stands for), with the same search and filter. */
    val phoneBooks: StateFlow<List<WorkSummary>> =
        (
            local?.let { source ->
                combine(source.phoneBooks(), localFilter, sort) { all, (query, filter), order ->
                    all.matching(query, filter).sortedBy(order)
                }
            }
                ?: flowOf(emptyList())
        ).stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), emptyList())

    fun onViewChange(view: LibraryView) {
        _view.value = view
        viewStore.remember(view)
    }

    /** Works only in unticked libraries. */
    private val excluded: Flow<Set<Long>> = visibility?.observeExcludedWorkIds() ?: flowOf(emptySet())

    /** The grid is keyed by these, not by [excluded]: that set grows as pages are cached, and would restart the list. */
    private val hiddenLibraries: Flow<Set<Long>> = visibility?.observeHiddenLibraryIds() ?: flowOf(emptySet())

    /** A new choice (of libraries, or a batch of hidden books) reached the server: what it listed before is stale. */
    private val sent: Flow<Int> = combine(visibility?.sent ?: flowOf(0), hidden?.sent ?: flowOf(0)) { a, b -> a + b }

    private data class GridKey(
        val query: String,
        val filter: LibraryFilter,
        val sort: LibrarySort,
        val hiddenLibraries: Set<Long>,
        val sent: Int,
        /** The server came back, or the user asked while it was away: load again. */
        val again: Int,
    )

    private val reachability = repository.reachability
    private val asked = MutableStateFlow(0)
    private val again: Flow<Int> = combine(reachability?.recoveries ?: flowOf(0), asked) { back, pulled -> back + pulled }

    /** Many books were hidden, unhidden or put in a folder here: the lists are asked for again. */
    fun listChanged() {
        asked.value++
        refreshContinue()
    }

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

    /** What the covers are marked with. */
    val copies: StateFlow<PhoneCopies> = repository.copies().stateIn(viewModelScope, SharingStarted.Eagerly, PhoneCopies())

    /** While offline, the series with at least one book of [onPhoneOnly]; null when nothing needs marking. */
    @OptIn(ExperimentalCoroutinesApi::class)
    val seriesOnPhoneOnly: StateFlow<Set<Long>?> =
        onPhoneOnly
            .mapLatest { here -> here?.let { repository.seriesOf(it) } }
            .stateIn(viewModelScope, SharingStarted.Eagerly, null)

    /** What the server is asked to filter by: "On this phone" is not its question. */
    private val serverFilter: Flow<LibraryFilter> = active.filterNotNull().map { it.copy(onPhone = false) }.distinctUntilChanged()

    /** What to leave out of the grid at once when hidden books are not shown: hidden here, known to the server or not. */
    private val hiddenHere: Flow<Set<Long>> =
        combine(showHidden, hidden?.observeHiddenIds() ?: flowOf(emptySet())) { shown, ids ->
            if (shown) emptySet() else ids
        }.distinctUntilChanged()

    /** How many screens show the grid now. */
    private val observers = MutableStateFlow(0)

    /** The grid. A new search or filter swaps the whole [PagingData]; typing is debounced. */
    val works: Flow<PagingData<WorkSummary>> =
        combine(
            bookQuery.debounce { if (it.isEmpty()) 0L else SEARCH_DEBOUNCE_MS },
            combine(serverFilter, activeSort.filterNotNull(), ::Pair),
            hiddenLibraries,
            combine(sent, again) { a, b -> a to b },
        ) { query, (filter, sort), libraries, (sent, again) -> GridKey(query.trim(), filter, sort, libraries, sent, again) }
            .distinctUntilChanged()
            .flatMapLatest { repository.works(it.query.ifEmpty { null }, it.filter, it.hiddenLibraries, it.sort) }
            .cachedIn(viewModelScope)
            .combine(hiddenHere) { page, out -> if (out.isEmpty()) page else page.filter { it.id !in out } }
            .onStart { observers.update { it + 1 } }
            .onCompletion { observers.update { it - 1 } }

    /**
     * The books the filter leaves, for the Series and Folders views and what is opened from them: null when nothing is
     * narrowed (everything matches).
     */
    private var matchedFor: LibraryFilter? = null

    val matching: StateFlow<MatchingWorks?> =
        combine(_view, active.filterNotNull(), hiddenLibraries, sent, again) { view, filter, libraries, sent, again ->
            val asked = filter.takeIf { view != LibraryView.Books && it.narrows }
            MatchKey(asked, libraries, sent, again)
        }.distinctUntilChanged()
            .flatMapLatest { key ->
                val filter = key.filter
                when {
                    filter == null -> {
                        flowOf(null)
                    }

                    filter.onPhone && local != null -> {
                        local.onThisPhone(filter.showHidden).map { books ->
                            MatchingWorks.of(books.matching("", filter).map { it.id to it.series?.id })
                        }
                    }

                    else -> {
                        flow {
                            // Loading the same filter again keeps what matched: nothing flashes back in meanwhile.
                            if (filter == matchedFor) {
                                emit(repository.matchingWorks(filter, key.hiddenLibraries))
                            } else {
                                emit(null)
                                emitAll(repository.matchingWorksLocalFirst(filter, key.hiddenLibraries))
                            }
                            matchedFor = filter
                        }
                    }
                }
            }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), null)

    private data class MatchKey(
        val filter: LibraryFilter?,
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
            showHidden,
        ) { items, hiddenNow, excludedNow, showHidden ->
            if (showHidden) items else items.filterNot { it.workId in hiddenNow || it.workId in excludedNow }
        }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), emptyList())

    init {
        refreshContinue()
        askAgainAfterOneFailure()
        checkStoredBooks()
        // Which sorts the server knows, for the menu.
        refreshOptions()
        viewModelScope.launch { reachability?.recoveries?.drop(1)?.collect { refreshContinue() } }
    }

    /**
     * The list could not be asked while the server is not known to be away (only that request failed): no recovery will
     * come to clear the offline line, so ask again after a growing pause.
     */
    private fun askAgainAfterOneFailure() {
        val server = reachability ?: return
        viewModelScope.launch {
            combine(repository.offline, server.online, observers) { failed, online, shown -> failed && online && shown > 0 }
                .distinctUntilChanged()
                .collectLatest { stuck ->
                    var attempt = 0
                    while (stuck) {
                        val seen = server.recoveries.value
                        server.awaitRetry(seen, attempt++)
                        if (server.recoveries.value == seen) asked.value++
                    }
                }
        }
    }

    /**
     * A genre or language filter looks only at what the phone knows: books cached before it kept those are left out, and
     * the filter line says so while the server does not answer for them.
     */
    val unchecked: StateFlow<Boolean> =
        combine(filter, offline, repository.observeUnchecked()) { filter, away, unknown ->
            unknown > 0 && (away || filter.onPhone) && (filter.genres.isNotEmpty() || filter.languages.isNotEmpty())
        }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), false)

    /** Once after an update: the stored books are asked about again, so that they have genres and languages. */
    private fun checkStoredBooks() {
        val source = filters ?: return
        viewModelScope.launch {
            if (repository.observeUnchecked().first() == 0) return@launch
            source.options.first { it.newServer }
            // Each time the server comes back, until it has answered for all of them.
            (reachability?.recoveries ?: flowOf(0)).first { repository.checkStoredBooks() }
        }
    }

    fun onQueryChange(value: String) {
        queries.value = queries.value + (_view.value to value)
    }

    fun select(workId: Long?) {
        _selectedWork.value = workId
    }

    /** Silent on failure: the cached row stays, and the grid shows the offline state itself. */
    fun refreshContinue() {
        viewModelScope.launch {
            try {
                repository.refreshContinue(filter.value.showHidden)
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                // offline or signed out: nothing to add to what the UI already shows
            }
        }
    }

    private fun List<WorkSummary>.sortedBy(sort: LibrarySort): List<WorkSummary> {
        val order = sort.comparator
        return sortedWith { a, b -> order.compare(a.sorting, b.sorting) }
    }

    private companion object {
        const val SEARCH_DEBOUNCE_MS = 300L
    }
}
