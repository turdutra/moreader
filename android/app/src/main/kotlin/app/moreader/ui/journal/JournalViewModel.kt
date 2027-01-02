package app.moreader.ui.journal

import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.moreader.data.api.ActivityInfoDto
import app.moreader.data.api.JournalSummaryDto
import app.moreader.data.api.StatsInfoDto
import app.moreader.data.journal.ClippingGroup
import app.moreader.data.journal.ClippingOrder
import app.moreader.data.journal.ClippingRepository
import app.moreader.data.journal.FinishForm
import app.moreader.data.journal.JournalBook
import app.moreader.data.journal.JournalData
import app.moreader.data.journal.JournalFilter
import app.moreader.data.journal.JournalRepository
import app.moreader.data.journal.ReviewDraft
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
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import java.time.LocalDate

/** A review being written or changed. */
data class Editing(
    /** The entry's key; `work-<id>` for a book with no read. */
    val key: String,
    val workId: Long,
    /** The book has no read yet: the editor asks "When did you read it?". */
    val needsDate: Boolean,
)

data class JournalUi(
    val filter: JournalFilter = JournalFilter(),
    /** The kind shown on a book's clippings page; null: all. */
    val clippingKind: ClippingGroup? = null,
    val clippingOrder: ClippingOrder = ClippingOrder.Newest,
    /** Entries opened up: the whole review. */
    val expanded: Set<String> = emptySet(),
    val editing: Editing? = null,
    val statsExpanded: Boolean = false,
    /** What the open editor holds; null while it is loading and while nothing was typed yet. */
    val draft: ReviewDraft? = null,
    /** The draft was read: the editor may show. */
    val draftReady: Boolean = false,
    val saveFailed: Boolean = false,
    /** The clipping whose note is being edited, and what is typed (null: not touched). */
    val noteFor: String? = null,
    val noteDraft: String? = null,
    val noteReady: Boolean = false,
)

data class JournalState(
    val ui: JournalUi = JournalUi(),
    /** Null until Room answered. */
    val data: JournalData? = null,
    val year: Int,
    val summary: JournalSummaryDto? = null,
    val stats: StatsInfoDto? = null,
    val activity: ActivityInfoDto? = null,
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
    /** Remembers which editor was open across the process dying. */
    private val saved: SavedStateHandle = SavedStateHandle(),
) : ViewModel() {
    private val ui = MutableStateFlow(JournalUi())

    /** Draft writes go one at a time, in the order they were typed. */
    private val drafts = Mutex()

    private val year = ui.map { it.filter.year ?: today().year }.distinctUntilChanged()

    val state: StateFlow<JournalState> =
        combine(
            ui,
            repository.observe(),
            year,
            year.flatMapLatest(repository::observeSummary),
            year.flatMapLatest { combine(repository.observeStats(it), repository.observeActivity(it), ::Pair) },
        ) { ui, data, year, summary, charts -> JournalState(ui, data, year, summary, charts.first, charts.second) }
            .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), JournalState(year = today().year))

    private val _export = MutableStateFlow<ExportState>(ExportState.Idle)
    val export: StateFlow<ExportState> = _export

    /** The book of an editor opened for a book the journal does not know yet. */
    private val _unlisted = MutableStateFlow<JournalBook?>(null)
    val unlisted: StateFlow<JournalBook?> = _unlisted

    private var refreshedYear: Int? = null
    private var saving = false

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
        repository.refreshActivity(year)
    }

    fun setFilter(filter: JournalFilter) {
        ui.update { it.copy(filter = filter) }
        val shown = filter.year ?: today().year
        if (shown != refreshedYear) viewModelScope.launch { refreshStats(shown) }
    }

    fun setClippingKind(kind: ClippingGroup?) = ui.update { it.copy(clippingKind = kind) }

    fun setClippingOrder(order: ClippingOrder) = ui.update { it.copy(clippingOrder = order) }

    fun toggle(key: String) = ui.update { it.copy(expanded = if (key in it.expanded) it.expanded - key else it.expanded + key) }

    fun expand(key: String) = ui.update { it.copy(expanded = it.expanded + key) }

    fun toggleStats() = ui.update { it.copy(statsExpanded = !it.statsExpanded) }

    fun edit(editing: Editing) {
        saved[EDITING] = listOf(editing.key, editing.workId.toString(), editing.needsDate.toString()).joinToString(SEPARATOR)
        ui.update { it.copy(editing = editing, draft = null, draftReady = false, saveFailed = false) }
        viewModelScope.launch {
            _unlisted.value = bookOf(editing.workId)
            val draft = drafts.withLock { repository.reviewDraft(editing.workId) }
            ui.update { if (it.editing == editing) it.copy(draft = draft, draftReady = true) else it }
        }
    }

    /** What the editor holds now: kept at once. */
    fun draft(draft: ReviewDraft) {
        val workId = ui.value.editing?.workId ?: return
        ui.update { it.copy(draft = draft) }
        viewModelScope.launch { drafts.withLock { repository.keepReviewDraft(workId, draft) } }
    }

    /** Closes the editor and drops what was typed (the screen asked first). */
    fun cancelEdit() {
        val workId = ui.value.editing?.workId ?: return
        close()
        viewModelScope.launch { drafts.withLock { repository.dropReviewDraft(workId) } }
    }

    private fun close() {
        saved.remove<String>(EDITING)
        ui.update { it.copy(editing = null, draft = null, draftReady = false, saveFailed = false) }
    }

    /**
     * Saves the review being edited. [readWhen] is set when the book gets its read with it ("I read this before"):
     * a month and year, or neither for "I don't remember". The editor closes only once Room has the text.
     */
    fun save(
        workId: Long,
        halfStars: Int?,
        body: String,
        readWhen: ReadWhen? = null,
    ) = once {
        val text = body.trim()
        stored(workId) {
            if (readWhen != null && (halfStars != null || text.isNotEmpty())) {
                shelf.addPastRead(workId, halfStars, text, readWhen.year, readWhen.month)
            } else {
                shelf.saveReview(workId, halfStars, text)
            }
        }
    }

    /** A second tap while the first is being stored must not make a second read of the book. */
    private fun once(save: suspend () -> Unit) {
        if (saving) return
        saving = true
        viewModelScope.launch {
            try {
                save()
            } finally {
                saving = false
            }
        }
    }

    /** The dates typed on a card. A year filter that would hide the card where it moves to is dropped. */
    fun saveDates(
        workId: Long,
        readId: Long?,
        form: FinishForm,
    ) {
        val year = ui.value.filter.year
        if (year != null && form.finishedOn?.year != year) setFilter(ui.value.filter.copy(year = null))
        once {
            try {
                shelf.setReadDates(workId, readId, form)
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                ui.update { it.copy(saveFailed = true) }
            }
        }
    }

    fun deleteReview(workId: Long) {
        viewModelScope.launch { stored(workId) { shelf.saveReview(workId, null, "") } }
    }

    private suspend fun stored(
        workId: Long,
        write: suspend () -> Unit,
    ) {
        ui.update { it.copy(saveFailed = false) }
        try {
            write()
        } catch (e: CancellationException) {
            throw e
        } catch (_: Exception) {
            ui.update { it.copy(saveFailed = true) }
            return
        }
        drafts.withLock { repository.dropReviewDraft(workId) }
        close()
    }

    // ---- the note of a clipping ----

    fun editNote(id: String) {
        saved[NOTE] = id
        ui.update { it.copy(noteFor = id, noteDraft = null, noteReady = false) }
        viewModelScope.launch {
            val draft = drafts.withLock { repository.noteDraft(id) }
            ui.update { if (it.noteFor == id) it.copy(noteDraft = draft, noteReady = true) else it }
        }
    }

    fun typeNote(text: String) {
        val id = ui.value.noteFor ?: return
        ui.update { it.copy(noteDraft = text) }
        viewModelScope.launch { drafts.withLock { repository.keepNoteDraft(id, text) } }
    }

    /** The dialog went away without a choice: what was typed stays for the next time. */
    fun closeNote() {
        saved.remove<String>(NOTE)
        ui.update { it.copy(noteFor = null, noteDraft = null, noteReady = false) }
    }

    /** "Cancel" after being asked: the typed note is gone. */
    fun discardNote() {
        val id = ui.value.noteFor ?: return
        closeNote()
        viewModelScope.launch { drafts.withLock { repository.dropNoteDraft(id) } }
    }

    fun setNote(
        id: String,
        note: String,
    ) {
        viewModelScope.launch {
            try {
                clippings.setNote(id, note)
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                return@launch // the dialog stays with the text
            }
            drafts.withLock { repository.dropNoteDraft(id) }
            closeNote()
        }
    }

    fun setGoal(
        year: Int,
        books: Int?,
    ) {
        viewModelScope.launch { repository.setGoal(year, books) }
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

    private companion object {
        const val EDITING = "editing"
        const val NOTE = "note"
        const val SEPARATOR = "\n"
    }

    // Last, so that everything it touches exists.
    init {
        saved.get<String>(EDITING)?.split(SEPARATOR)?.takeIf { it.size == 3 }?.let { (key, work, needsDate) ->
            work.toLongOrNull()?.let { edit(Editing(key, it, needsDate.toBoolean())) }
        }
        saved.get<String>(NOTE)?.let(::editNote)
    }
}

/** When a book was read, as far as the user remembers. */
data class ReadWhen(
    val year: Int?,
    val month: Int?,
)
