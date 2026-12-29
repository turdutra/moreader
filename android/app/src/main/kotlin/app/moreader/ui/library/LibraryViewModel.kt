package app.moreader.ui.library

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import androidx.paging.PagingData
import androidx.paging.cachedIn
import androidx.paging.filter
import androidx.paging.map
import app.moreader.data.library.FilterOptions
import app.moreader.data.library.LibraryFilter
import app.moreader.data.library.LibraryFilters
import app.moreader.data.library.LibrarySort
import app.moreader.data.library.Membership
import app.moreader.data.library.SavedFilter
import app.moreader.data.library.SavedRule
import app.moreader.data.library.SeriesSort
import app.moreader.data.library.SeriesSortKey
import app.moreader.data.library.ShelfChoice
import app.moreader.data.library.ShelfLibrary
import app.moreader.data.library.SortKey
import app.moreader.data.library.TagChoice
import app.moreader.data.library.entryOrder
import app.moreader.data.library.filterFromRules
import app.moreader.data.library.onShelves
import app.moreader.data.library.shelvesNamed
import app.moreader.data.model.ContinueItem
import app.moreader.data.model.LibraryCard
import app.moreader.data.model.SeriesEntry
import app.moreader.data.model.WorkSummary
import app.moreader.data.phone.LocalBooks
import app.moreader.data.phone.LocalBooks.Companion.matching
import app.moreader.data.repo.LibraryRepository
import app.moreader.data.repo.MatchingWorks
import app.moreader.data.repo.PhoneCopies
import app.moreader.data.sync.HiddenRepository
import app.moreader.data.sync.LibraryVisibilityRepository
import app.moreader.ui.common.LibraryTap
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.FlowPreview
import kotlinx.coroutines.delay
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
import kotlinx.coroutines.flow.firstOrNull
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.mapLatest
import kotlinx.coroutines.flow.onCompletion
import kotlinx.coroutines.flow.onStart
import kotlinx.coroutines.flow.runningFold
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.transformLatest
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

private fun shownView(
    view: LibraryView,
    entries: Boolean?,
    shelved: Boolean = false,
) = if (shelved || (view == LibraryView.Series && entries == true)) LibraryView.Books else view

/** A reading list's books in its order, with what the search and the filter leave ("My order", ADR 0036). */
data class ShelfOrder(
    val shelf: Long,
    val books: List<WorkSummary>,
    /** Books can be moved: nothing but the shelf narrows the list. */
    val movable: Boolean = true,
    /** Books on the shelf whose details this phone does not have yet. */
    val unknown: Int = 0,
)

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
    /** Shelves and saved filters (ADR 0036); null when there is no account. */
    private val library: ShelfLibrary? = null,
) : ViewModel() {
    private val _view = MutableStateFlow(viewStore.lastView())

    /**
     * Whether books and series are one list (ADR 0034). Null until it is known: the server was never asked, and is being
     * asked now. An older server keeps the three views.
     *
     * Once no server without `features.library_entries` is left to support, this goes, and with it the Series view
     * ([SeriesListViewModel], its sorting), `LibraryRepository.works` and `matching`'s use for series.
     */
    val entries: StateFlow<Boolean?> =
        (
            filters
                ?.entries
                // Once said, it stays said: a resync drops what is stored and the answer comes again.
                ?.runningFold(null as Boolean?) { last, now -> now ?: last }
                ?.transformLatest {
                    if (it == null) delay(FIRST_ANSWER_MS)
                    emit(it ?: false)
                }
                ?: flowOf(false)
        ).stateIn(viewModelScope, SharingStarted.Eagerly, if (filters == null) false else null)

    /**
     * Whether the server has shelves and one filter (ADR 0036): the Library is then one list. An older server keeps the
     * Folders view and the screens that go with it; once none is left to support, those go (ui/folders, `FilterSheet`'s
     * six formats, the folder dialogs of the book pages).
     */
    val shelved: StateFlow<Boolean> =
        (filters?.shelved ?: flowOf(false)).map { it == true }.stateIn(viewModelScope, SharingStarted.Eagerly, false)

    /** Books, series or folders; a saved "Series" is "Books" where the series are among the books. */
    val view: StateFlow<LibraryView> =
        combine(_view, entries, shelved, ::shownView)
            .stateIn(viewModelScope, SharingStarted.Eagerly, shownView(_view.value, entries.value, shelved.value))

    private val shelfList: Flow<List<ShelfChoice>> = library?.shelves ?: flowOf(emptyList())

    private val createdShelves: Flow<Map<Long, Long>> = library?.created ?: flowOf(emptyMap())

    /** Each view remembers its own search while the app runs; the filter is the same in all three. */
    private val queries = MutableStateFlow<Map<LibraryView, String>>(emptyMap())

    val query: StateFlow<String> =
        combine(view, queries) { view, all -> all[view].orEmpty() }.stateIn(viewModelScope, SharingStarted.Eagerly, "")

    private val onPhoneDefault = MutableStateFlow(viewStore.onPhoneByDefault(account))

    private val defaultFilter: Flow<LibraryFilter> =
        combine(filters?.saved ?: flowOf(LibraryFilter.NONE), onPhoneDefault, shelved) { saved, onPhone, shelves ->
            (if (shelves) saved.withEbooks() else saved).copy(onPhone = onPhone && local != null)
        }.distinctUntilChanged()

    /** Applied in this run of the app; null: the default, also when it changes (another device's "Make default"). */
    private val applied = MutableStateFlow<LibraryFilter?>(null)

    /** Null until the stored default was read, so that no unfiltered list flashes past. */
    private val active: StateFlow<LibraryFilter?> =
        combine(applied, defaultFilter, shelved, shelfList, createdShelves) { chosen, default, shelves, known, created ->
            val filter = chosen ?: default
            if (!shelves || library == null) {
                filter
            } else {
                filter.onShelves(known.mapTo(HashSet()) { it.id }, created, library.synced())
            }
        }.stateIn(viewModelScope, SharingStarted.Eagerly, null)

    /** What changes a list that is filtered by shelves: what is on them, and whether the server knows. */
    private data class ShelfState(
        val waiting: Boolean = false,
        val members: Set<Pair<Long, Long>> = emptySet(),
    )

    private val shelfState: Flow<ShelfState> =
        active
            .filterNotNull()
            .map { it.shelves }
            .distinctUntilChanged()
            .flatMapLatest { ids ->
                val source = library
                if (ids.isEmpty() || source == null) {
                    flowOf(ShelfState())
                } else {
                    combine(source.waiting, source.members(ids), ::ShelfState)
                }
            }.distinctUntilChanged()

    /** The filter in force, for all three views. */
    val filter: StateFlow<LibraryFilter> =
        active.map { it ?: LibraryFilter.NONE }.stateIn(viewModelScope, SharingStarted.Eagerly, LibraryFilter.NONE)

    /** Whether what is in force differs from the default: "Back to default" is offered. */
    val changed: StateFlow<Boolean> =
        combine(applied, defaultFilter) { chosen, default -> chosen != null && chosen != default }
            .stateIn(viewModelScope, SharingStarted.Eagerly, false)

    private val uses = MutableStateFlow(viewStore.useCounts(account))

    val options: StateFlow<FilterOptions> =
        combine(filters?.options ?: flowOf(FilterOptions()), shelfList, library?.saved ?: flowOf(emptyList()), uses) {
            options,
            shelves,
            saved,
            used,
            ->
            if (options.shelved) options.copy(shelves = shelves, saved = saved, uses = used) else options
        }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), FilterOptions())

    /** When the filter sheet opens: asks for the genres and libraries there are now. */
    fun refreshOptions() {
        val source = filters ?: return
        viewModelScope.launch { source.refresh() }
    }

    /** "Apply": until the app is closed. */
    fun applyFilter(filter: LibraryFilter) {
        // What was applied a moment ago counts, also before [LibraryViewModel.filter] has caught up.
        val before = applied.value ?: this.filter.value
        if (shelved.value) countUses(before, filter)
        applied.value = filter
        if (filter.showHidden != before.showHidden) refreshContinue()
    }

    /** "Make default": applies it, keeps it in the account; "On this phone" stays on this device. */
    fun makeDefault(filter: LibraryFilter) {
        applyFilter(filter)
        setDefaultFilter(filter)
    }

    /** A genre tapped on a book page: the books of that genre, applied like a choice in the sheet. */
    fun showGenre(slug: String) = show(LibraryFilter(genres = setOf(slug)))

    fun showTag(tag: String) = show(LibraryFilter(tags = setOf(tag)))

    fun showShelf(id: Long) = show(LibraryFilter(shelves = setOf(id)))

    /** A tap on a shelf, genre or tag of a book's page. */
    fun show(tap: LibraryTap) =
        when (tap) {
            is LibraryTap.Shelf -> showShelf(tap.id)
            is LibraryTap.Genre -> showGenre(tap.slug)
            is LibraryTap.Tag -> showTag(tap.tag)
        }

    private fun show(only: LibraryFilter) {
        onViewChange(LibraryView.Books)
        queries.value = queries.value - LibraryView.Books
        applyFilter(only.copy(showHidden = filter.value.showHidden))
    }

    /** What is ticked now and was not before counts as one use of it. */
    private fun countUses(
        before: LibraryFilter,
        after: LibraryFilter,
    ) {
        val fresh =
            (after.shelves - before.shelves).map(FilterOptions::useKey) + (after.genres - before.genres).map(FilterOptions::useKey)
        if (fresh.isEmpty()) return
        val counts = uses.value.toMutableMap()
        fresh.forEach { counts[it] = (counts[it] ?: 0) + 1 }
        uses.value = counts
        viewStore.setUseCounts(account, counts)
    }

    // ---- saved filters and shelves (ADR 0036) ----

    /** A saved filter shows as ticks where the sheet can say it, else as its rules under its name. */
    fun applySaved(saved: SavedFilter) {
        val source = library
        if (source != null && shelvesNamed(saved.json).isNotEmpty()) {
            // A filter whose shelf is gone would show more books than it meant: it is not applied, and a line says so.
            viewModelScope.launch {
                val known = source.shelves.first().mapTo(HashSet()) { it.id }
                val created = source.created.first()
                val gone = source.synced() && shelvesNamed(saved.json).any { (created[it] ?: it) !in known }
                if (gone) _goneFilter.value = saved.name else apply(saved)
            }
        } else {
            apply(saved)
        }
    }

    private val _goneFilter = MutableStateFlow<String?>(null)

    /** The saved filter that was not applied because a shelf it names is gone. */
    val goneFilter: StateFlow<String?> = _goneFilter

    fun goneFilterShown() {
        _goneFilter.value = null
    }

    private fun apply(saved: SavedFilter) {
        val ticks = filterFromRules(saved.json) ?: LibraryFilter(rule = SavedRule(saved.id, saved.name, saved.json))
        applyFilter(ticks.copy(showHidden = filter.value.showHidden, savedFrom = true))
    }

    private val _shelfProblem = MutableStateFlow<Throwable?>(null)

    /** Why the last change of a shelf or saved filter could not be made. */
    val shelfProblem: StateFlow<Throwable?> = _shelfProblem

    fun shelfProblemShown() {
        _shelfProblem.value = null
    }

    private fun onShelves(change: suspend ShelfLibrary.() -> Unit) {
        val source = library ?: return
        viewModelScope.launch {
            try {
                source.change()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                _shelfProblem.value = e
            }
        }
    }

    fun renameShelf(
        id: Long,
        name: String,
    ) = onShelves { rename(id, name) }

    fun setShelfOrdered(
        id: Long,
        ordered: Boolean,
    ) = onShelves { setOrdered(id, ordered) }

    fun deleteShelf(id: Long) = onShelves { delete(id) }

    fun renameSaved(
        id: Long,
        name: String,
    ) = onShelves { renameSaved(id, name) }

    fun deleteSaved(id: Long) = onShelves { deleteSaved(id) }

    /** "Save this filter": needs the server, and says so when it cannot. */
    fun saveFilter(
        name: String,
        filter: LibraryFilter,
    ) = onShelves { saveFilter(name, filter) }

    private val tagQuery = MutableStateFlow("")

    /** The tags that contain what was typed in the sheet; null while nothing was. */
    val foundTags: StateFlow<List<TagChoice>?> =
        tagQuery
            .map { it.trim() }
            .debounce { if (it.isEmpty()) 0L else SEARCH_DEBOUNCE_MS }
            .distinctUntilChanged()
            .mapLatest { if (it.isEmpty()) null else filters?.findTags(it) }
            .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), null)

    fun onTagQuery(query: String) {
        tagQuery.value = query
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
        combine(appliedSort, defaultSortFlow, orderedShelf()) { chosen, default, shelf ->
            chosen?.takeUnless { it.key == SortKey.Shelf && shelf == null } ?: default
        }.stateIn(viewModelScope, SharingStarted.Eagerly, null)

    /** The reading list "My order" is offered for: the filter's one shelf, when it keeps an order. */
    private fun orderedShelf(): Flow<Long?> =
        combine(active, shelved, shelfList) { filter, shelves, known ->
            val id = filter?.shelves?.singleOrNull()
            id?.takeIf { shelves && filter.rule == null && known.any { it.id == id && it.ordered } }
        }.distinctUntilChanged()

    val myOrderShelf: StateFlow<Long?> = orderedShelf().stateIn(viewModelScope, SharingStarted.Eagerly, null)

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

    /** The order of the phone's own books and of the cards it puts together itself. */
    private val phoneOrder: Flow<Pair<LibrarySort, Boolean>> = combine(sort, entries.map { it == true }, ::Pair)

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
                    combine(local.onThisPhone(hiddenToo), localFilter, phoneOrder, shelfState) {
                        all,
                        (query, filter),
                        (order, cards),
                        _,
                        ->
                        onPhoneMatching(all, query, filter, cards).sortedBy(order, cards)
                    }
                } else {
                    flowOf(emptyList())
                }
            }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), emptyList())

    /** The search and filter for the books on this phone, with what their rows do not say (ADR 0036). */
    private suspend fun onPhoneMatching(
        books: List<WorkSummary>,
        query: String,
        filter: LibraryFilter,
        inSeriesName: Boolean = false,
    ): List<WorkSummary> {
        if (!Membership.needed(filter)) return books.matching(query, filter, inSeriesName)
        val member = repository.membership(filter)
        return books
            .map { book -> book.facts?.let { book.copy(facts = member.add(it, book.id)) } ?: book }
            .matching(query, filter, inSeriesName)
    }

    /** [onThisPhone] as the grid shows it: the same books, a series' put together (ADR 0034). */
    val onThisPhoneCards: StateFlow<List<LibraryCard>> =
        combine(onThisPhone, phoneOrder, showHidden) { books, (order, cards), hiddenToo ->
            if (cards) repository.phoneCards(books, order, hiddenToo) else books
        }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), emptyList())

    /** The books of a series the filter in force leaves, for its page; null: all. */
    fun matchingOfSeries(seriesId: Long): Flow<Set<Long>?> =
        active.filterNotNull().distinctUntilChanged().flatMapLatest { filter ->
            val source = local
            if (filter.onPhone && source != null) {
                source.onThisPhone(filter.showHidden).map { books ->
                    onPhoneMatching(books, "", filter).filter { it.series?.id == seriesId }.mapTo(HashSet()) { it.id }
                }
            } else {
                repository.matchingOfSeries(seriesId, filter)
            }
        }

    /** The phone books mixed into the Books view (not those the server's copy stands for), with the same search and filter. */
    val phoneBooks: StateFlow<List<WorkSummary>> =
        (
            local?.let { source ->
                combine(source.phoneBooks(), localFilter, phoneOrder) { all, (query, filter), (order, cards) ->
                    all.matching(query, filter).sortedBy(order, cards)
                }
            }
                ?: flowOf(emptyList())
        ).stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), emptyList())

    fun onViewChange(view: LibraryView) {
        val view = shownView(view, entries.value)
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
        val entries: Boolean = false,
        val shelf: ShelfState = ShelfState(),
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
        // The server may have been updated since it was last asked what it can do.
        if (entries.value != true) refreshOptions()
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

    /** Hidden here, to be left out at once: books, and series with no stored book left to show. */
    private data class Out(
        val works: Set<Long>,
        val series: Set<Long>,
    )

    private val out: Flow<Out> =
        hiddenHere
            .flatMapLatest { works ->
                if (works.isEmpty() || hidden == null) {
                    flowOf(Out(works, emptySet()))
                } else {
                    // Asked only while something is hidden: these look at every stored book.
                    combine(hidden.observeSeriesWithHidden(), hidden.observeSeriesWithVisible()) { withHidden, withVisible ->
                        Out(works, withHidden - withVisible)
                    }
                }
            }.distinctUntilChanged()

    /**
     * The grid: books, and with [entries] series among them. A new search or filter swaps the whole [PagingData]; typing
     * is debounced.
     */
    val works: Flow<PagingData<LibraryCard>> =
        combine(
            bookQuery.debounce { if (it.isEmpty()) 0L else SEARCH_DEBOUNCE_MS },
            // A shelf's own order is shown from the shelf ([shelfOrder]), not paged.
            combine(serverFilter, activeSort.filterNotNull().map { if (it.key == SortKey.Shelf) LibrarySort.DEFAULT else it }, ::Pair),
            hiddenLibraries,
            combine(sent, again, entries.filterNotNull()) { a, b, c -> Triple(a, b, c) },
            shelfState,
        ) { query, (filter, sort), libraries, (sent, again, cards), shelf ->
            GridKey(query.trim(), filter, sort, libraries, sent, again, cards, shelf)
        }.distinctUntilChanged()
            .flatMapLatest {
                val query = it.query.ifEmpty { null }
                if (it.entries) {
                    repository.entries(query, it.filter, it.hiddenLibraries, it.sort, storedOnly = it.shelf.waiting)
                } else {
                    repository
                        .works(query, it.filter, it.hiddenLibraries, it.sort, storedOnly = it.shelf.waiting)
                        .map { page -> page.map<WorkSummary, LibraryCard> { work -> work } }
                }
            }.cachedIn(viewModelScope)
            .combine(out) { page, out ->
                if (out.works.isEmpty()) {
                    page
                } else {
                    page.filter { it.id !in if (it is SeriesEntry) out.series else out.works }
                }
            }.onStart { observers.update { it + 1 } }
            .onCompletion { observers.update { it - 1 } }

    /**
     * The books the filter leaves, for the Series and Folders views and what is opened from them: null when nothing is
     * narrowed (everything matches).
     */
    private var matchedFor: LibraryFilter? = null

    val matching: StateFlow<MatchingWorks?> =
        combine(view, active.filterNotNull(), hiddenLibraries, sent, again) { view, filter, libraries, sent, again ->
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
                            MatchingWorks.of(onPhoneMatching(books, "", filter).map { it.id to it.series?.id })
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
        keepForOffline()
        // A shelf made here keeps what was counted for it under the server's id.
        viewModelScope.launch {
            createdShelves.collect { created ->
                val counts = uses.value.toMutableMap()
                for ((temporary, real) in created) {
                    counts.remove(FilterOptions.useKey(temporary))?.let { counts[FilterOptions.useKey(real)] = it }
                }
                if (counts != uses.value) {
                    uses.value = counts
                    viewStore.setUseCounts(account, counts)
                }
            }
        }
        refreshContinue()
        askAgainAfterOneFailure()
        checkStoredBooks()
        // Which sorts the server knows, for the menu.
        refreshOptions()
        viewModelScope.launch {
            reachability?.recoveries?.drop(1)?.collect {
                refreshContinue()
                if (entries.value != true) refreshOptions()
            }
        }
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
        combine(filter, offline, repository.observeUnchecked(), shelfState) { filter, away, unknown, _ ->
            val local = away || filter.onPhone
            local &&
                (
                    (unknown > 0 && (filter.genres.isNotEmpty() || filter.languages.isNotEmpty())) ||
                        // A tag or saved filter the server was never asked about.
                        ((filter.tags.isNotEmpty() || filter.rule != null) && !repository.membership(filter).complete)
                )
        }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), false)

    /** What is asked about ahead, so that the filter says the same without the server. */
    private data class Kept(
        val tags: Set<String>,
        val rule: SavedRule?,
        val shelves: Set<Long>,
        val again: Int,
    )

    private fun keepForOffline() {
        viewModelScope.launch {
            combine(shelved, active.filterNotNull(), defaultFilter, again) { shelves, now, default, again ->
                if (shelves) {
                    Kept(now.tags + default.tags, now.rule, (now.shelves + default.shelves).filterTo(HashSet()) { it > 0 }, again)
                } else {
                    Kept(emptySet(), null, emptySet(), 0)
                }
            }.distinctUntilChanged()
                .collectLatest { kept ->
                    if (kept.tags.isNotEmpty() || kept.rule != null) repository.keepAnswers(kept.tags, kept.rule)
                    kept.shelves.forEach { library?.keep(it) }
                }
        }
    }

    /** "My order": the reading list's books as it keeps them; null when another sort is in force. */
    val shelfOrder: StateFlow<ShelfOrder?> =
        combine(myOrderShelf, activeSort.map { it?.key == SortKey.Shelf }.distinctUntilChanged()) { shelf, mine ->
            shelf?.takeIf { mine }
        }.distinctUntilChanged()
            .flatMapLatest { shelf ->
                val source = library
                if (shelf == null || source == null) {
                    flowOf(null)
                } else {
                    combine(source.books(shelf), source.bookIds(shelf), leftByShelfSearch(), hiddenHere, excluded) {
                        books,
                        ids,
                        left,
                        hidden,
                        unticked,
                        ->
                        val out = if (filter.value.showHidden) emptySet() else hidden + unticked
                        ShelfOrder(
                            shelf,
                            books.filter { (left == null || it.id in left) && it.id !in out },
                            movable = left == null,
                            unknown = (ids.size - books.size).coerceAtLeast(0),
                        )
                    }
                }
            }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), null)

    /** The books the search and the rest of the filter leave on the shelf; null: all of them. */
    private fun leftByShelfSearch(): Flow<Set<Long>?> =
        combine(queries.map { it[LibraryView.Books].orEmpty().trim() }, active.filterNotNull(), shelfState, ::Triple)
            .distinctUntilChanged()
            .flatMapLatest { (query, filter, shelf) ->
                flow {
                    if (query.isEmpty() && !filter.copy(shelves = emptySet()).narrows) {
                        emit(null)
                        return@flow
                    }
                    val phone = if (filter.onPhone) repository.onThisPhone().first() else null

                    fun Collection<Long>.here() = filterTo(HashSet()) { phone == null || it in phone }
                    emit(repository.cachedIds(query.ifEmpty { null }, filter).here())
                    if (!shelf.waiting) repository.shelfOrderIds(query.ifEmpty { null }, filter)?.let { emit(it.here()) }
                }
            }

    fun removeFromShelf(
        shelf: Long,
        workId: Long,
    ) = onShelves { remove(shelf, listOf(workId)) }

    /** Moves a book of "My order" one place up (-1) or down (+1). */
    fun moveInShelf(
        workId: Long,
        delta: Int,
    ) {
        val order = shelfOrder.value ?: return
        onShelves { move(order.shelf, bookIds(order.shelf).first(), order.books.map { it.id }, workId, delta) }
    }

    /** Once after an update: the stored books are asked about again, so that they have genres and languages. */
    private fun checkStoredBooks() {
        val source = filters ?: return
        viewModelScope.launch {
            if (repository.observeUnchecked().first() == 0) return@launch
            source.options.first { it.newServer }
            // Each time the server comes back, until it has answered for all of them.
            (reachability?.recoveries ?: flowOf(0)).firstOrNull { repository.checkStoredBooks() }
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

    private fun List<WorkSummary>.sortedBy(
        sort: LibrarySort,
        cards: Boolean,
    ): List<WorkSummary> {
        val order = if (cards) entryOrder(sort) else sort.comparator
        return sortedWith { a, b -> order.compare(a.sorting, b.sorting) }
    }

    private companion object {
        const val SEARCH_DEBOUNCE_MS = 300L

        /** How long the first list waits to hear whether series come among the books, when the phone was never told. */
        const val FIRST_ANSWER_MS = 1_500L
    }
}
