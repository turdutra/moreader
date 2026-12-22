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
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.first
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
)

/** Selecting many books or series and what is done with them (ADR 0028). */
class SelectionViewModel(
    private val repository: SelectionRepository,
    private val hidden: HiddenRepository,
    private val folders: FolderRepository,
    private val saved: SavedStateHandle = SavedStateHandle(),
    /** After something was changed here: the lists are loaded again. */
    private val onChanged: () -> Unit = {},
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

    private val _dialog = MutableStateFlow<SelectionDialog?>(null)
    val dialog: StateFlow<SelectionDialog?> = _dialog

    private val _message = MutableStateFlow<SelectionMessage?>(null)
    val message: StateFlow<SelectionMessage?> = _message

    private val _busy = MutableStateFlow(false)

    /** An action is being prepared. */
    val busy: StateFlow<Boolean> = _busy

    private val _hiddenSeries = MutableStateFlow<Set<Long>>(emptySet())

    /** Series hidden here since the app started: left out of the list before the server says so. */
    val hiddenSeries: StateFlow<Set<Long>> = _hiddenSeries

    /** Whether something selected is hidden, so "Unhide" is offered. */
    val canUnhide: StateFlow<Boolean> =
        combine(_selection, hidden.observeHiddenIds(), hidden.observeSeriesWithHidden(), _hiddenSeries) { now, books, series, here ->
            if (now.view == LibraryView.Series) {
                now.ids.any { it in series || it in here }
            } else {
                now.ids.any { it in books }
            }
        }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), false)

    /** Counts changes of the selection made by ending it: a late answer for an ended one is dropped. */
    private var generation = 0

    fun onSearch(next: SelectionSearch) {
        if (next == search) return
        search = next
        asking?.cancel()
        matching = null
        _matchCount.value = null
        // Switching between Books and Series ends the selection.
        if (_selection.value.active && next.view != _selection.value.view) clear()
    }

    fun start() = set(Selection(search.view, active = true))

    fun toggle(id: Long) = set(_selection.value.toggle(search.view, id))

    fun clear() {
        generation++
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
                val ids = ask(asked) ?: return@launch
                if (asked != search) return@launch
                matching = asked to ids
                _matchCount.value = ids.size
            }
    }

    fun selectAll() {
        val asked = search
        val started = generation
        viewModelScope.launch {
            val ids = matching?.takeIf { it.first == asked }?.second ?: ask(asked) ?: return@launch
            // The search changed, or the selection was ended, before the answer came.
            if (asked != search || started != generation) return@launch
            set(_selection.value.add(asked.view, ids))
        }
    }

    private suspend fun ask(asked: SelectionSearch): List<Long>? =
        attempt {
            val query = asked.query.trim().ifEmpty { null }
            when (asked.view) {
                LibraryView.Books -> repository.bookIds(query, asked.filter, asked.sort)
                LibraryView.Series -> repository.seriesIds(query, asked.filter, asked.seriesSort)
                LibraryView.Folders -> emptyList()
            }
        }

    fun hide() =
        act {
            val (works, skipped) = targets(includeHidden = false) ?: return@act
            val series = seriesSelected()
            if (works.size > 1) {
                _dialog.value = SelectionDialog.ConfirmHide(works, series, skipped)
            } else {
                hideNow(works, series, skipped)
            }
        }

    fun confirmHide() {
        val asked = _dialog.value as? SelectionDialog.ConfirmHide ?: return
        _dialog.value = null
        act { hideNow(asked.workIds, asked.seriesIds, asked.skipped) }
    }

    private suspend fun hideNow(
        works: List<Long>,
        series: Set<Long>,
        skipped: Int,
    ) {
        if (works.isEmpty() && series.isEmpty()) {
            _message.value = SelectionMessage(skipped = skipped)
            return
        }
        val newly = hidden.hideAll(works)
        _hiddenSeries.update { it + series }
        done(SelectionMessage(hidden = newly.size, skipped = skipped, undo = newly, undoSeries = series))
    }

    fun unhide() =
        act {
            val (works, skipped) = targets(includeHidden = true) ?: return@act
            val series = seriesSelected()
            val shown = hidden.unhideAll(works)
            _hiddenSeries.update { it - series }
            done(SelectionMessage(shown = shown.size, skipped = skipped))
        }

    fun undo(of: SelectionMessage) {
        viewModelScope.launch {
            val shown = hidden.unhideAll(of.undo)
            _hiddenSeries.update { it - of.undoSeries }
            onChanged()
            _message.value = SelectionMessage(shown = shown.size)
        }
    }

    fun chooseFolder() =
        act {
            val (works, skipped) = targets(includeHidden = search.filter.showHidden) ?: return@act
            if (works.isEmpty()) {
                _message.value = SelectionMessage(skipped = skipped)
            } else {
                val choices = folders.observeFolders().first().filterNot { it.smart }
                _dialog.value = SelectionDialog.ChooseFolder(works, choices, skipped)
            }
        }

    fun addToFolder(folder: Folder) {
        val asked = _dialog.value as? SelectionDialog.ChooseFolder ?: return
        _dialog.value = null
        act {
            folders.addWorks(folder.id, asked.workIds)
            done(SelectionMessage(addedTo = folder.name, skipped = asked.skipped))
        }
    }

    fun dismissDialog() {
        _dialog.value = null
    }

    fun messageShown(shown: SelectionMessage) {
        _message.compareAndSet(shown, null)
    }

    private fun seriesSelected(): Set<Long> = _selection.value
        .takeIf { it.view == LibraryView.Series }
        ?.ids
        .orEmpty()

    /** The books an action is about, and how many phone books it leaves out; null when that cannot be known now. */
    private suspend fun targets(includeHidden: Boolean): Pair<List<Long>, Int>? {
        val now = _selection.value
        if (now.ids.isEmpty()) return null
        if (now.view == LibraryView.Series) {
            val volumes = repository.volumes(now.ids.toList(), includeHidden)
            if (volumes == null) {
                _message.value = SelectionMessage(unknownSeries = true)
                return null
            }
            return volumes to 0
        }
        val works = repository.serverBooks(now.ids)
        return works to now.ids.size - works.size
    }

    private fun done(message: SelectionMessage) {
        clear()
        matching = null
        _matchCount.value = null
        onChanged()
        _message.value = message
    }

    private fun act(block: suspend () -> Unit) {
        if (_busy.value) return
        _busy.value = true
        viewModelScope.launch {
            try {
                attempt { block() }
            } finally {
                _busy.value = false
            }
        }
    }

    /** A refusal (a folder that is gone, a login that ended) leaves the selection as it is. */
    private suspend fun <T> attempt(block: suspend () -> T): T? =
        try {
            block()
        } catch (e: CancellationException) {
            throw e
        } catch (_: Exception) {
            null
        }

    private fun set(next: Selection) {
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
