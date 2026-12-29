package app.moreader.ui.folders

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.moreader.data.model.WorkSummary
import app.moreader.data.sync.Folder
import app.moreader.data.sync.FolderException
import app.moreader.data.sync.FolderRepository
import app.moreader.ui.downloads.DownloadRequester
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch

/** A folder and how deep it sits (0 = top level), in the order the tree is shown. */
data class FolderRow(
    val folder: Folder,
    val depth: Int,
)

data class FoldersState(
    val rows: List<FolderRow> = emptyList(),
    /** A refusal to word for the user ("a folder cannot move into itself"). */
    val message: FolderException? = null,
)

/** The folders as a tree: parents first, siblings in their order, a folder whose parent is gone shown at the top. Every folder once. */
fun treeOf(folders: List<Folder>): List<FolderRow> {
    val ids = folders.map { it.id }.toSet()
    val byParent = folders.groupBy { it.parentId?.takeIf { p -> p in ids } }
    val out = mutableListOf<FolderRow>()
    val shown = HashSet<Long>()

    fun show(
        folder: Folder,
        depth: Int,
    ) {
        if (!shown.add(folder.id)) return
        out += FolderRow(folder, depth)
        byParent[folder.id].orEmpty().forEach { show(it, depth + 1) }
    }
    byParent[null].orEmpty().forEach { show(it, 0) }
    // Two devices can each have moved a folder into the other's: such a circle hangs under nothing, and is still shown.
    folders.forEach { show(it, 0) }
    return out
}

/** Every folder that [id] may move into: not itself, not under itself, no smart folders. */
fun movableTargets(
    rows: List<FolderRow>,
    id: Long,
): List<FolderRow> {
    val doomed = mutableSetOf(id)
    var changed = true
    while (changed) {
        changed = false
        for (r in rows) if (r.folder.parentId in doomed && doomed.add(r.folder.id)) changed = true
    }
    return rows.filter { it.folder.id !in doomed && !it.folder.smart }
}

class FoldersViewModel(
    private val repository: FolderRepository,
) : ViewModel() {
    private val message = MutableStateFlow<FolderException?>(null)

    val state: StateFlow<FoldersState> =
        combine(repository.observeFolders(), message) { folders, message -> FoldersState(treeOf(folders), message) }
            .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), FoldersState())

    /** The books of each folder, for the counts of what the Library's chips leave. */
    val members: StateFlow<Map<Long, Set<Long>>> =
        repository.observeMembers().stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), emptyMap())

    /** A smart folder's books are only known by asking the server. */
    fun refreshSmart(ids: List<Long>) {
        viewModelScope.launch { ids.forEach { repository.refreshWorks(it) } }
    }

    private fun launchChecked(block: suspend () -> Unit) {
        viewModelScope.launch {
            try {
                block()
                message.value = null
            } catch (e: CancellationException) {
                throw e
            } catch (e: FolderException) {
                message.value = e
            }
        }
    }

    fun create(
        name: String,
        parentId: Long?,
        readingList: Boolean,
    ) = launchChecked { repository.create(name, parentId, readingList) }

    fun rename(
        id: Long,
        name: String,
    ) = launchChecked { repository.rename(id, name) }

    fun move(
        id: Long,
        parentId: Long?,
    ) = launchChecked { repository.move(id, parentId) }

    fun delete(id: Long) = launchChecked { repository.delete(id) }

    fun dismissMessage() {
        message.value = null
    }
}

data class FolderState(
    val folder: Folder? = null,
    val works: List<WorkSummary> = emptyList(),
    /** Works in the folder whose details are not cached yet (offline, never loaded). */
    val unknownWorks: Int = 0,
    /** Why the last change could not be made (the folder is gone, say). */
    val message: FolderException? = null,
)

/** One folder: its works in order, remove, reorder (reading lists) and download all. */
class FolderViewModel(
    private val repository: FolderRepository,
    private val folderId: Long,
    val downloads: DownloadRequester?,
) : ViewModel() {
    private val message = MutableStateFlow<FolderException?>(null)

    /** A folder opened just after it was made gets its id from the server while it is on screen. */
    @OptIn(ExperimentalCoroutinesApi::class)
    val state: StateFlow<FolderState> =
        repository
            .observeId(folderId)
            .flatMapLatest { id ->
                combine(
                    repository.observeFolders(),
                    repository.observeWorks(id),
                    repository.observeWorkIds(id),
                    message,
                ) { folders, works, ids, message ->
                    FolderState(folders.firstOrNull { it.id == id }, works, (ids.size - works.size).coerceAtLeast(0), message)
                }
            }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), FolderState())

    init {
        viewModelScope.launch { repository.refreshWorks(folderId) }
    }

    fun remove(workId: Long) = change { repository.removeWork(folderId, workId) }

    private fun change(block: suspend () -> Unit) {
        viewModelScope.launch {
            try {
                block()
                message.value = null
            } catch (e: FolderException) {
                message.value = e
            }
        }
    }

    /** Moves a work one place up (-1) or down (+1) in a reading list. */
    fun move(
        workId: Long,
        delta: Int,
    ) {
        val order = state.value.works
            .map { it.id }
            .toMutableList()
        val from = order.indexOf(workId)
        val to = from + delta
        if (from < 0 || to !in order.indices) return
        order.add(to, order.removeAt(from))
        change { repository.reorder(folderId, order) }
    }

    /**
     * Downloads the folder's works in its reading order. The order is the membership's, so works whose details this
     * device has not cached yet are included; a smart folder has what the server last answered.
     */
    fun downloadAll() {
        val requester = downloads ?: return
        viewModelScope.launch {
            val ids =
                if (state.value.folder?.smart == true) {
                    state.value.works.map { it.id }
                } else {
                    repository.observeWorkIds(repository.observeId(folderId).first()).first()
                }
            if (ids.isNotEmpty()) requester.request(ids)
        }
    }
}
