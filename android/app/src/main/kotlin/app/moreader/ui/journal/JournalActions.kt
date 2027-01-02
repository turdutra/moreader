package app.moreader.ui.journal

import app.moreader.data.journal.Clipping
import app.moreader.data.journal.ClippingGroup
import app.moreader.data.journal.ClippingOrder
import app.moreader.data.journal.FinishForm
import app.moreader.data.journal.FinishMode
import app.moreader.data.journal.JournalFilter
import app.moreader.data.journal.ReviewDraft

/** What the Journal screen can ask for. */
data class JournalActions(
    val onFilter: (JournalFilter) -> Unit = {},
    val onClippingKind: (ClippingGroup?) -> Unit = {},
    val onClippingOrder: (ClippingOrder) -> Unit = {},
    val onToggle: (key: String) -> Unit = {},
    val onExpand: (key: String) -> Unit = {},
    val onToggleStats: () -> Unit = {},
    val onEdit: (Editing) -> Unit = {},
    val onCancelEdit: () -> Unit = {},
    val onSave: (workId: Long, halfStars: Int?, body: String, readWhen: ReadWhen?) -> Unit = { _, _, _, _ -> },
    val onDeleteReview: (workId: Long) -> Unit = {},
    val onDates: (workId: Long, readId: Long?, form: FinishForm) -> Unit = { _, _, _ -> },
    val onGoal: (year: Int, books: Int?) -> Unit = { _, _ -> },
    val onNote: (id: String, note: String) -> Unit = { _, _ -> },
    val onEditNote: (id: String) -> Unit = {},
    val onTypeNote: (String) -> Unit = {},
    val onCloseNote: () -> Unit = {},
    val onDiscardNote: () -> Unit = {},
    val onDraft: (ReviewDraft) -> Unit = {},
    val onDelete: (id: String) -> Unit = {},
    val onOpenClipping: (Clipping) -> Unit = {},
    val onOpenBook: (workId: Long) -> Unit = {},
    /** The page of one book's clippings, at [clipping] when given. */
    val onOpenClippings: (workId: Long, clipping: String?) -> Unit = { _, _ -> },
    val onExport: () -> Unit = {},
    /** "Words" in the menu; null: the server has no such list. */
    val onWords: (() -> Unit)? = null,
    val onImport: () -> Unit = {},
)

/** Where a link into the journal leads: an entry, with its editor or not. */
data class JournalTarget(
    val readId: Long? = null,
    val workId: Long? = null,
    val edit: Boolean = false,
)

object JournalTags {
    const val LIST = "journal-list"
    const val SEARCH = "journal-search"
    const val FILTER = "journal-filter"
    const val MENU = "journal-menu"
    const val WORDS = "journal-words"
    const val EXPORT = "journal-export"
    const val IMPORT = "journal-import"
    const val STATS = "journal-stats"
    const val CHART = "journal-chart"
    const val GOAL = "journal-goal"
    const val GOAL_LINE = "journal-goal-line"
    const val SET_GOAL = "journal-set-goal"
    const val GENRES = "journal-genres"
    const val CALENDAR = "journal-calendar"
    const val YOUR_YEAR = "journal-your-year"
    const val EDITOR = "journal-editor"
    const val EDITOR_BODY = "journal-editor-body"
    const val SAVE = "journal-save"
    const val WHEN_UNKNOWN = "journal-when-unknown"
    const val WHEN_MONTH = "journal-when-month"
    const val BOOK_CLIPPINGS = "book-clippings"
    const val BOOK_CLIPPINGS_KIND = "book-clippings-kind"
    const val BOOK_CLIPPINGS_ORDER = "book-clippings-order"
    const val BOOK_CLIPPINGS_SEARCH = "book-clippings-search"

    fun volume(workId: Long) = "book-clippings-volume-$workId"

    fun wholeSeries(whole: Boolean) = "book-clippings-series-$whole"

    const val NOTE = "journal-note"
    const val NOTE_SAVE = "journal-note-save"

    fun entry(key: String) = "journal-entry-$key"

    fun edit(key: String) = "journal-edit-$key"

    fun write(key: String) = "journal-write-$key"

    fun dates(key: String) = "journal-dates-$key"

    const val DATES_SHEET = "journal-dates-sheet"
    const val DATES_SAVE = "journal-dates-save"
    const val DATES_STARTED = "journal-dates-started"

    fun mode(mode: FinishMode) = "journal-dates-${mode.name}"

    fun clippingsRow(key: String) = "journal-clippings-row-$key"

    fun matched(key: String) = "journal-matched-$key"

    fun clipping(id: String) = "journal-clipping-$id"

    fun loadPicture(id: String) = "journal-load-picture-$id"

    fun openInBook(id: String) = "journal-open-in-book-$id"

    fun clippingMenu(id: String) = "journal-clipping-menu-$id"
}
