package app.moreader.ui.journal

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.moreader.data.api.JournalSummaryDto
import app.moreader.data.api.StatsInfoDto
import app.moreader.data.journal.ClippingFilter
import app.moreader.data.journal.ClippingRepository
import app.moreader.data.journal.JournalBook
import app.moreader.data.journal.JournalData
import app.moreader.data.journal.JournalFilter
import app.moreader.data.journal.JournalRepository
import app.moreader.data.repo.toLoadError
import app.moreader.data.sync.ShelfRepository
import app.moreader.ui.annotations.ExportState
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import java.time.LocalDate

/** Timeline or all the clippings across books. */
enum class JournalView { Timeline, Clippings }

/** A review being written or changed. */
data class Editing(
    /** The entry's key; `work-<id>` for a book with no read. */
    val key: String,
    val workId: Long,
    /** The book has no read yet: the editor asks "When did you read it?". */
    val needsDate: Boolean,
)

data class JournalUi(
    val view: JournalView = JournalView.Timeline,
    val filter: JournalFilter = JournalFilter(),
    val clippingFilter: ClippingFilter = ClippingFilter(),
    /** Entries opened up: the whole review and the clippings strip. */
    val expanded: Set<String> = emptySet(),
    val editing: Editing? = null,
    val statsExpanded: Boolean = false,
)

data class JournalState(
    val ui: JournalUi = JournalUi(),
    /** Null until Room answered. */
    val data: JournalData? = null,
    val year: Int,
    val summary: JournalSummaryDto? = null,
    val stats: StatsInfoDto? = null,
)

/** The Journal tab, and the journal opened at one entry from a book page or the "saved" message. */
@OptIn(ExperimentalCoroutinesApi::class)
class JournalViewModel(
    private val repository: JournalRepository,
    private val shelf: ShelfRepository,
    val clippings: ClippingRepository,
    /** Pulls the server's changes; silent when there is no network. */
    private val syncNow: suspend () -> Unit = {},
    /** The title and cover of a book that is not in the journal yet (a first review from its page). */
    private val bookOf: suspend (Long) -> JournalBook? = { null },
    private val today: () -> LocalDate = LocalDate::now,
) : ViewModel() {
    private val ui = MutableStateFlow(JournalUi())

    private val year = ui.map { it.filter.year ?: today().year }.distinctUntilChanged()

    val state: StateFlow<JournalState> =
        combine(
            ui,
            repository.observe(),
            year,
            year.flatMapLatest(repository::observeSummary),
            year.flatMapLatest(repository::observeStats),
        ) { ui, data, year, summary, stats -> JournalState(ui, data, year, summary, stats) }
            .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), JournalState(year = today().year))

    private val _export = MutableStateFlow<ExportState>(ExportState.Idle)
    val export: StateFlow<ExportState> = _export

    /** The book of an editor opened for a book the journal does not know yet. */
    private val _unlisted = MutableStateFlow<JournalBook?>(null)
    val unlisted: StateFlow<JournalBook?> = _unlisted

    private var refreshedYear: Int? = null

    /** Asks the server for what Room cannot know; every part of it fails quietly offline. */
    fun refresh() {
        viewModelScope.launch {
            val shown = ui.value.filter.year ?: today().year
            try {
                syncNow()
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                // offline: Room has what was synced before
            }
            repository.refreshBooks()
            refreshStats(shown)
        }
    }

    private suspend fun refreshStats(year: Int) {
        refreshedYear = year
        repository.refreshSummary(year)
        repository.refreshStats(year)
    }

    fun setView(view: JournalView) = ui.update { it.copy(view = view) }

    fun setFilter(filter: JournalFilter) {
        ui.update { it.copy(filter = filter) }
        val shown = filter.year ?: today().year
        if (shown != refreshedYear) viewModelScope.launch { refreshStats(shown) }
    }

    fun setClippingFilter(filter: ClippingFilter) = ui.update { it.copy(clippingFilter = filter) }

    fun toggle(key: String) = ui.update { it.copy(expanded = if (key in it.expanded) it.expanded - key else it.expanded + key) }

    fun expand(key: String) = ui.update { it.copy(expanded = it.expanded + key) }

    fun toggleStats() = ui.update { it.copy(statsExpanded = !it.statsExpanded) }

    fun edit(editing: Editing) {
        ui.update { it.copy(editing = editing) }
        viewModelScope.launch { _unlisted.value = bookOf(editing.workId) }
    }

    fun cancelEdit() = ui.update { it.copy(editing = null) }

    /**
     * Saves the review being edited. [readWhen] is set when the book gets its read with it ("I read this before"):
     * a month and year, or neither for "I don't remember".
     */
    fun save(
        workId: Long,
        halfStars: Int?,
        body: String,
        readWhen: ReadWhen? = null,
    ) {
        viewModelScope.launch {
            val text = body.trim()
            if (readWhen != null && (halfStars != null || text.isNotEmpty())) {
                shelf.addPastRead(workId, halfStars, text, readWhen.year, readWhen.month)
            } else {
                shelf.saveReview(workId, halfStars, text)
            }
            ui.update { it.copy(editing = null) }
        }
    }

    fun deleteReview(workId: Long) {
        viewModelScope.launch {
            shelf.saveReview(workId, null, "")
            ui.update { it.copy(editing = null) }
        }
    }

    fun setGoal(
        year: Int,
        books: Int?,
    ) {
        viewModelScope.launch { repository.setGoal(year, books) }
    }

    fun setNote(
        id: String,
        note: String,
    ) {
        viewModelScope.launch { clippings.setNote(id, note) }
    }

    fun delete(id: String) {
        viewModelScope.launch { clippings.remove(id) }
    }

    fun export() {
        if (_export.value == ExportState.Working) return
        _export.value = ExportState.Working
        val year = ui.value.filter.year
        viewModelScope.launch {
            _export.value =
                try {
                    ExportState.Ready(repository.export(year))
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

/** When a book was read, as far as the user remembers. */
data class ReadWhen(
    val year: Int?,
    val month: Int?,
)
