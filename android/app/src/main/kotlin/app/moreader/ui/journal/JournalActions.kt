package app.moreader.ui.journal

import app.moreader.data.journal.Clipping
import app.moreader.data.journal.ClippingFilter
import app.moreader.data.journal.JournalFilter
import app.moreader.data.journal.ReviewDraft

/** What the Journal screen can ask for. */
data class JournalActions(
    val onView: (JournalView) -> Unit = {},
    val onFilter: (JournalFilter) -> Unit = {},
    val onClippingFilter: (ClippingFilter) -> Unit = {},
    val onToggle: (key: String) -> Unit = {},
    val onExpand: (key: String) -> Unit = {},
    val onToggleStats: () -> Unit = {},
    val onEdit: (Editing) -> Unit = {},
    val onCancelEdit: () -> Unit = {},
    val onSave: (workId: Long, halfStars: Int?, body: String, readWhen: ReadWhen?) -> Unit = { _, _, _, _ -> },
    val onDeleteReview: (workId: Long) -> Unit = {},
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
    val onExport: () -> Unit = {},
)

/** Where a link into the journal leads: an entry (with its editor) or a clipping. */
data class JournalTarget(
    val readId: Long? = null,
    val workId: Long? = null,
    val edit: Boolean = false,
    val clippingId: String? = null,
)

object JournalTags {
    const val LIST = "journal-list"
    const val SEARCH = "journal-search"
    const val FILTER = "journal-filter"
    const val MENU = "journal-menu"
    const val EXPORT = "journal-export"
    const val STATS = "journal-stats"
    const val CHART = "journal-chart"
    const val GOAL = "journal-goal"
    const val EDITOR = "journal-editor"
    const val EDITOR_BODY = "journal-editor-body"
    const val SAVE = "journal-save"
    const val WHEN_UNKNOWN = "journal-when-unknown"
    const val WHEN_MONTH = "journal-when-month"
    const val CLIPPINGS = "journal-clippings"
    const val NOTE = "journal-note"
    const val NOTE_SAVE = "journal-note-save"

    fun view(view: JournalView) = "journal-view-${view.name}"

    fun entry(key: String) = "journal-entry-$key"

    fun edit(key: String) = "journal-edit-$key"

    fun write(key: String) = "journal-write-$key"

    fun strip(key: String) = "journal-strip-$key"

    fun clipping(id: String) = "journal-clipping-$id"

    fun loadPicture(id: String) = "journal-load-picture-$id"

    fun clippingMenu(id: String) = "journal-clipping-menu-$id"
}
