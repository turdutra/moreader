package app.moreader.ui.detail

import app.moreader.data.db.DownloadEntity
import app.moreader.data.model.ReadStatus
import app.moreader.data.model.WorkItem
import app.moreader.data.sync.Folder
import app.moreader.data.sync.Mark
import app.moreader.data.sync.MyRead
import app.moreader.data.sync.MyReview
import app.moreader.data.sync.ReadDraft
import app.moreader.ui.downloads.DownloadPrompt

/** What is the signed-in user's own about a work, from Room (so it shows and changes offline). */
data class WorkPersonal(
    val hidden: Boolean = false,
    val review: MyReview? = null,
    /** Where the user is with the book: the latest read's status, or null. */
    val status: ReadStatus? = null,
    /** The downloads of this work's items, by item id. */
    val downloads: Map<Long, DownloadEntity> = emptyMap(),
    /** The user's own (normal) folders, and the ids of the ones that hold this work. */
    val folders: List<Folder> = emptyList(),
    val inFolders: Set<Long> = emptySet(),
    val downloadPrompt: DownloadPrompt? = null,
    /** The reading history, newest first. */
    val reads: List<MyRead> = emptyList(),
    /** Highlights and bookmarks by item id. */
    val marks: Map<Long, List<Mark>> = emptyMap(),
    /** The device knows about the review / the reads (also their removal): the cached summary is not asked. */
    val reviewKnown: Boolean = false,
    val readsKnown: Boolean = false,
    /** How many clippings the user has of this book. */
    val clippings: Int = 0,
)

data class WorkPersonalActions(
    val onHide: () -> Unit,
    val onUnhide: () -> Unit,
    val onStatus: (ReadStatus) -> Unit,
    val onRating: (Int?) -> Unit,
    val onSaveReview: (rating: Int?, body: String) -> Unit,
    val onDownload: (WorkItem) -> Unit,
    val onRemoveDownload: (itemId: Long) -> Unit,
    val onRetryDownload: (itemId: Long) -> Unit,
    val onToggleFolder: (folderId: Long, add: Boolean) -> Unit,
    val onConfirmDownload: () -> Unit,
    val onDismissDownload: () -> Unit,
    /** Null id: a new past read. */
    val onSaveRead: (id: Long?, draft: ReadDraft) -> Unit = { _, _ -> },
    val onDeleteRead: (id: Long) -> Unit = {},
    val onDeleteMark: (item: WorkItem, markId: String) -> Unit = { _, _ -> },
    /** The Markdown export of the whole book, asked through one of its items. */
    val onExportNotes: (itemId: Long) -> Unit = {},
    /** A new shelf with this book on it (ADR 0036). */
    val onNewShelf: (name: String) -> Unit = {},
)

object PersonalTags {
    const val HIDE = "personal-hide"
    const val UNHIDE = "personal-unhide"
    const val HIDDEN_BADGE = "personal-hidden-badge"
    const val RATING = "personal-rating"
    const val CLEAR = "personal-rating-clear"
    const val KEEP = "personal-rating-keep"
    const val REVIEW = "personal-review"
    const val REVIEW_BODY = "personal-review-body"
    const val REVIEW_TEXT = "personal-review-text"
    const val REVIEW_SAVE = "personal-review-save"
    const val REVIEW_SKIP = "personal-review-skip"
    const val REVIEW_WRITE = "personal-review-write"
    const val REVIEW_DELETE = "personal-review-delete"
    const val FOLDERS = "personal-folders"
    const val STATUS = "personal-status"
    const val HISTORY = "personal-history"
    const val JOURNAL = "personal-journal"
    const val OPEN_JOURNAL = "personal-open-journal"
    const val CLIPPINGS = "personal-clippings"
    const val NOTES = "personal-notes"

    fun status(status: ReadStatus) = "personal-status-${status.wire}"

    fun rating(halfStars: Int) = "personal-rating-$halfStars"

    fun folder(id: Long) = "personal-folder-$id"

    fun readEdit(id: Long) = "personal-read-edit-$id"

    fun readDelete(id: Long) = "personal-read-delete-$id"

    fun markDelete(id: String) = "personal-mark-delete-$id"
}
