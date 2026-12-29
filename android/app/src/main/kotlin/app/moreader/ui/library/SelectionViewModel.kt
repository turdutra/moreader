package app.moreader.ui.library

import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.moreader.data.library.LibraryFilter
import app.moreader.data.library.LibrarySort
import app.moreader.data.library.SeriesSort
import app.moreader.data.repo.SelectionRepository
import app.moreader.data.sync.Folder
import app.moreader.data.sync.FolderRepository
import app.moreader.data.sync.HiddenRepository
import app.moreader.ui.downloads.DownloadRequester
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.emptyFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** What the list on screen is of: "Select all" takes what matches this. */
data class SelectionSearch(
    val view: LibraryView = LibraryView.Books,
    val query: String = "",
    val filter: LibraryFilter = LibraryFilter.NONE,
    val sort: LibrarySort = LibrarySort.DEFAULT,
    val seriesSort: SeriesSort = SeriesSort(),
    /** Books and series are one list (ADR 0034): what is selected are books. */
    val entries: Boolean = false,
)

/** What is asked before an action goes on. */
sealed interface SelectionDialog {
    data class ConfirmHide(
        val workIds: List<Long>,
        val seriesIds: Set<Long>,
        val skipped: Int,
    ) : SelectionDialog

    data class ChooseFolder(
        val workIds: List<Long>,
        val folders: List<Folder>,
        val skipped: Int,
    ) : SelectionDialog
}

/** What happened, for the message at the bottom. */
data class SelectionMessage(
    val hidden: Int = 0,
    val shown: Int = 0,
    val addedTo: String? = null,
    /** Books only on this phone, which were left out. */
    val skipped: Int = 0,
    /** The volumes of a selected series are not stored here and the server cannot be asked: nothing was done. */
    val unknownSeries: Boolean = false,
    /** What Undo unhides: exactly what the action hid. */
    val undo: List<Long> = emptyList(),
    val undoSeries: Set<Long> = emptySet(),
    /** Why nothing was done. */
    val failure: Throwable? = null,
)

/** Selecting many books or series and what is done with them (ADR 0028). */
class SelectionViewModel(
    private val repository: SelectionRepository,
    private val hidden: HiddenRepository,
    private val folders: FolderRepository,
    private val saved: SavedStateHandle = SavedStateHandle(),
    /** The server's series list arrived. */
    serverSeriesLoads: Flow<Unit> = emptyFlow(),
    /** After something was changed here: the lists are loaded again. */
    private val onChanged: () -> Unit = {},
    /** "Download all" of a shelf (ADR 0036): the flow of a book, series or folder. Null: nothing can be kept here. */
    val downloads: DownloadRequester? = null,
    /** Whether a change of a shelf has not reached the server, whose lists are behind until then. */
    private val shelvesWaiting: Flow<Boolean> = flowOf(false),
) : ViewModel() {
    private var search = SelectionSearch()

    private val _selection = MutableStateFlow(restore())
    val selection: StateFlow<Selection> = _selection

    /** The answer to "what matches [first]", once asked for. */
    private var matching: Pair<SelectionSearch, List<Long>>? = null
    private var asking: Job? = null

    private val _matchCount = MutableStateFlow<Int?>(null)

    /** How many "Select all" would take; null while that is not known. */
    val matchCount: StateFlow<Int?> = _matchCount

    private val _seriesBooks = MutableStateFlow<Map<Long, List<Long>>>(emptyMap())

    /** The books each series card stands for, under the search in force; known for those asked about. */
    val seriesBooks: StateFlow<Map<Long, List<Long>>> = _seriesBooks
    private val askingSeries = HashSet<Long>()

    private val _dialog = MutableStateFlow<SelectionDialog?>(null)
    val dialog: StateFlow<SelectionDialog?> = _dialog

    private val _message = MutableStateFlow<SelectionMessage?>(null)
    val message: StateFlow<SelectionMessage?> = _message

    private val _busy = MutableStateFlow(false)

    /** An action is being prepared. */
    val busy: StateFlow<Boolean> = _busy

    private val hiddenHere = MutableStateFlow<Set<Long>>(emptySet())

    /**
     * Series hidden here and not yet by the server's list: left out of it. One with a book that is shown again (from its
     * page, or on the web) is not among them.
     */
    val hiddenSeries: StateFlow<Set<Long>> =
        combine(hiddenHere, hidden.observeSeriesWithVisible()) { here, visible -> here - visible }
            .stateIn(viewModelScope, SharingStarted.Eagerly, emptySet())

    /** Whether something selected is hidden, so "Unhide" is offered. */
    val canUnhide: StateFlow<Boolean> =
        combine(_selection, hidden.observeHiddenIds(), hidden.observeSeriesWithHidden(), hiddenSeries) { now, books, series, here ->
            if (now.view == LibraryView.Series) {
                now.ids.any { it in series || it in here }
            } else {
                now.ids.any { it in books }
            }
        }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), false)

    /** Counts changes of the selection made by ending it: a late answer for an ended one is dropped. */
    private var generation = 0

    /** Counts every change of the selection: an action about an older one is dropped. */
    private var changes = 0

    init {
        viewModelScope.launch {
            // With nothing left to send, the server's list says which series are hidden.
            serverSeriesLoads.collect { if (!hidden.pending()) hiddenHere.value = emptySet() }
        }
    }

    fun onSearch(next: SelectionSearch) {
        if (next == search) return
        search = next
        asking?.cancel()
        matching = null
        _matchCount.value = null
        forgetSeries()
        // Switching between Books and Series ends the selection.
        if (_selection.value.active && next.view != _selection.value.view) clear()
    }

    fun start() = set(Selection(search.view, active = true))

    fun toggle(id: Long) = set(_selection.value.toggle(search.view, id))

    /** While selecting, a series card on screen: finds out which books it stands for, to say how many are selected. */
    fun needSeries(seriesId: Long) {
        if (seriesId !in _seriesBooks.value) askSeries(seriesId, toggle = false)
    }

    /** A long press, or a tap while selecting, on a series card (ADR 0034). */
    fun toggleSeries(seriesId: Long) {
        val known = _seriesBooks.value[seriesId]
        if (known != null) {
            set(_selection.value.toggleAll(search.view, known))
            return
        }
        // Selecting starts at once; the books follow.
        if (!_selection.value.active) start()
        askSeries(seriesId, toggle = true)
    }

    /** The series that are to be toggled when their books are known. */
    private val toToggle = HashSet<Long>()

    private fun askSeries(
        seriesId: Long,
        toggle: Boolean,
    ) {
        if (toggle) toToggle += seriesId
        if (!askingSeries.add(seriesId)) return
        val asked = search
        val started = generation

        fun stale() = asked != search || started != generation
        viewModelScope.launch {
            val ids =
                attempt(report = { !stale() && seriesId in toToggle }) {
                    repository.seriesBooks(asked.query.trim().ifEmpty { null }, asked.filter, seriesId)
                }
            if (stale()) return@launch
            askingSeries -= seriesId
            val wanted = toToggle.remove(seriesId)
            if (ids == null) return@launch
            if (ids.isEmpty()) {
                if (wanted) _message.value = SelectionMessage(unknownSeries = true)
                return@launch
            }
            _seriesBooks.update { it + (seriesId to ids) }
            if (wanted && _selection.value.active) set(_selection.value.toggleAll(asked.view, ids))
        }
    }

    private fun forgetSeries() {
        _seriesBooks.value = emptyMap()
        askingSeries.clear()
        toToggle.clear()
    }

    fun clear() {
        generation++
        toToggle.clear()
        askingSeries.clear()
        _dialog.value = null
        set(Selection())
    }

    /** The menu opened: finds out how many "Select all" would take. */
    fun countMatching() {
        val asked = search
        if (matching?.first == asked) return
        asking?.cancel()
        asking =
            viewModelScope.launch {
                // Only the count: a failure is said when "Select all" is tapped.
                val ids = attempt(report = { false }) { ask(asked) } ?: return@launch
                if (asked != search) return@launch
                matching = asked to ids
                _matchCount.value = ids.size
            }
    }

    fun selectAll() {
        val asked = search
        val started = generation

        // The search changed, or the selection was ended, before the answer came.
        fun stale() = asked != search || started != generation
        viewModelScope.launch {
            val ids =
                matching?.takeIf { it.first == asked }?.second
                    ?: attempt(report = { !stale() }) { ask(asked) }
                    ?: return@launch
            if (stale()) return@launch
            set(_selection.value.add(asked.view, ids))
        }
    }

    private suspend fun ask(asked: SelectionSearch): List<Long> {
        val query = asked.query.trim().ifEmpty { null }
        return when (asked.view) {
            LibraryView.Books -> {
                if (asked.entries) {
                    repository.entryBookIds(query, asked.filter, asked.sort)
                } else {
                    repository.bookIds(query, asked.filter, asked.sort)
                }
            }

            LibraryView.Series -> {
                repository.seriesIds(query, asked.filter, asked.seriesSort)
            }

            LibraryView.Folders -> {
                emptyList()
            }
        }
    }

    fun hide() =
        act { now, stamp ->
            val (works, skipped) = targets(now, stamp, includeHidden = false) ?: return@act
            val series = seriesOf(now)
            if (works.size > 1) {
                _dialog.value = SelectionDialog.ConfirmHide(works, series, skipped)
            } else {
                hideNow(works, series, skipped, stamp)
            }
        }

    fun confirmHide() {
        val asked = _dialog.value as? SelectionDialog.ConfirmHide ?: return
        _dialog.value = null
        act { _, stamp -> hideNow(asked.workIds, asked.seriesIds, asked.skipped, stamp) }
    }

    private suspend fun hideNow(
        works: List<Long>,
        series: Set<Long>,
        skipped: Int,
        stamp: Int,
    ) {
        if (works.isEmpty() && series.isEmpty()) {
            _message.value = SelectionMessage(skipped = skipped)
            return
        }
        val newly = hidden.hideAll(works)
        hiddenHere.update { it + series }
        done(SelectionMessage(hidden = newly.size, skipped = skipped, undo = newly, undoSeries = series), stamp)
    }

    fun unhide() =
        act { now, stamp ->
            val (works, skipped) = targets(now, stamp, includeHidden = true) ?: return@act
            val shown = hidden.unhideAll(works)
            hiddenHere.update { it - seriesOf(now) }
            done(SelectionMessage(shown = shown.size, skipped = skipped), stamp)
        }

    fun undo(of: SelectionMessage) {
        viewModelScope.launch {
            attempt(report = { true }) {
                val shown = hidden.unhideAll(of.undo)
                hiddenHere.update { it - of.undoSeries }
                onChanged()
                _message.value = SelectionMessage(shown = shown.size)
            }
        }
    }

    fun chooseFolder() =
        act { now, stamp ->
            val (works, skipped) = targets(now, stamp, includeHidden = search.filter.showHidden) ?: return@act
            if (works.isEmpty()) {
                _message.value = SelectionMessage(skipped = skipped)
            } else {
                val choices = folders.observeFolders().first().filterNot { it.smart }
                if (stamp == changes) _dialog.value = SelectionDialog.ChooseFolder(works, choices, skipped)
            }
        }

    /** [name] is what is said of it: a shelf's is its path. */
    fun addToFolder(
        folder: Folder,
        name: String = folder.name,
    ) {
        val asked = _dialog.value as? SelectionDialog.ChooseFolder ?: return
        _dialog.value = null
        act { _, stamp ->
            folders.addWorks(folder.id, asked.workIds)
            done(SelectionMessage(addedTo = name, skipped = asked.skipped), stamp)
        }
    }

    /** Takes the selected books off the shelf the Library is filtered by (ADR 0036). Their files and pages stay. */
    fun removeFromShelf(shelf: Long) =
        act { now, stamp ->
            val (works, _) = targets(now, stamp, includeHidden = true) ?: return@act
            works.forEach { folders.removeWork(shelf, it) }
            if (stamp == changes) clear()
            matching = null
            _matchCount.value = null
            forgetSeries()
            onChanged()
        }

    /**
     * Downloads the books of [shelf], the one the Library is filtered by, that are shown: in the shelf's order, and only
     * what the search and the rest of the filter leave. Without either it is the shelf itself, also books whose details
     * this phone does not have yet.
     */
    fun downloadShelf(shelf: Long) {
        val requester = downloads ?: return
        val asked = search
        viewModelScope.launch {
            val ids =
                attempt(report = { true }) {
                    val members = folders.observeWorkIds(folders.observeId(shelf).first()).first()
                    val query = asked.query.trim().ifEmpty { null }
                    if (query == null && !asked.filter.copy(shelves = emptySet()).narrows) {
                        repository.shownOf(members, asked.filter)
                    } else {
                        val shown =
                            if (shelvesWaiting.first()) {
                                repository.storedBooks(query, asked.filter, asked.sort)
                            } else {
                                ask(asked)
                            }.toHashSet()
                        members.filter { it in shown }
                    }
                } ?: return@launch
            if (ids.isNotEmpty()) requester.request(ids)
        }
    }

    /** A new shelf (ADR 0036) with the books that were asked about. */
    fun addToNewShelf(name: String) {
        val asked = _dialog.value as? SelectionDialog.ChooseFolder ?: return
        _dialog.value = null
        act { _, stamp ->
            folders.createShelf(name, asked.workIds)
            done(SelectionMessage(addedTo = name.trim(), skipped = asked.skipped), stamp)
        }
    }

    fun dismissDialog() {
        _dialog.value = null
    }

    fun messageShown(shown: SelectionMessage) {
        _message.compareAndSet(shown, null)
    }

    private fun seriesOf(of: Selection): Set<Long> = of.ids.takeIf { of.view == LibraryView.Series }.orEmpty()

    /**
     * The books an action on [now] is about, and how many phone books it leaves out; null when that cannot be known, or
     * the selection was ended or changed while finding out.
     */
    private suspend fun targets(
        now: Selection,
        stamp: Int,
        includeHidden: Boolean,
    ): Pair<List<Long>, Int>? {
        if (now.ids.isEmpty()) return null
        if (now.view == LibraryView.Series) {
            val volumes = repository.volumes(now.ids.toList(), includeHidden)
            if (stamp != changes) return null
            if (volumes == null) {
                _message.value = SelectionMessage(unknownSeries = true)
                return null
            }
            return volumes.take(MAX_SELECTION) to 0
        }
        val works = repository.serverBooks(now.ids)
        return works to now.ids.size - works.size
    }

    private fun done(
        message: SelectionMessage,
        stamp: Int,
    ) {
        // What was selected since stays.
        if (stamp == changes) clear()
        matching = null
        _matchCount.value = null
        forgetSeries()
        onChanged()
        _message.value = message
    }

    /** Runs an action on the selection as it is now. */
    private fun act(block: suspend (Selection, Int) -> Unit) {
        if (_busy.value) return
        _busy.value = true
        val now = _selection.value
        val stamp = changes
        viewModelScope.launch {
            try {
                attempt(report = { stamp == changes }) { block(now, stamp) }
            } finally {
                _busy.value = false
            }
        }
    }

    /** A failure (a folder that is gone, a login that ended, a busy server) is said, and the selection stays. */
    private suspend fun <T> attempt(
        report: () -> Boolean,
        block: suspend () -> T,
    ): T? =
        try {
            block()
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            if (report()) _message.value = SelectionMessage(failure = e)
            null
        }

    private fun set(next: Selection) {
        if (next != _selection.value) changes++
        _selection.value = next
        saved[ACTIVE] = next.active
        saved[VIEW] = next.view.name
        saved[IDS] = encodeIds(next.ids)
    }

    private fun restore(): Selection {
        if (saved.get<Boolean>(ACTIVE) != true) return Selection()
        val view = LibraryView.entries.firstOrNull { it.name == saved.get<String>(VIEW) } ?: return Selection()
        // The list comes back on the view it was left on.
        search = SelectionSearch(view)
        return Selection(view, decodeIds(saved.get<ByteArray>(IDS) ?: ByteArray(0)), active = true)
    }

    private companion object {
        const val ACTIVE = "selection-active"
        const val VIEW = "selection-view"
        const val IDS = "selection-ids"
    }
}
