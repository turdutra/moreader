package app.moreader.ui.detail

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.moreader.AccountServices
import app.moreader.data.api.ApiException
import app.moreader.data.model.ItemKind
import app.moreader.data.model.ItemProgress
import app.moreader.data.model.WorkDetail
import app.moreader.data.model.WorkItem
import app.moreader.data.repo.LibraryRepository
import app.moreader.data.repo.LoadError
import app.moreader.data.repo.toBookFormat
import app.moreader.data.repo.toLoadError
import app.moreader.ui.downloads.DownloadRequester
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

data class WorkDetailState(
    /** From the cache: what was loaded before shows at once, the refresh then updates it. */
    val work: WorkDetail? = null,
    val refreshing: Boolean = true,
    val error: LoadError? = null,
    /** The saved position of the audio, comic and ebook items, by item id (empty while offline or never opened). */
    val progress: Map<Long, ItemProgress> = emptyMap(),
    /** The user's own data about the work (status, rating, hidden, downloads, folders); null where there is no account. */
    val personal: WorkPersonal? = null,
)

class WorkDetailViewModel(
    private val repository: LibraryRepository,
    private val workId: Long,
    private val account: AccountServices? = null,
) : ViewModel() {
    /** The download flow of this screen (plan, confirm, queue); null without an account. */
    private val requester = account?.let { DownloadRequester(it.downloads, viewModelScope) }

    private val refresh = MutableStateFlow(Pair(true, null as LoadError?))

    private val progress = MutableStateFlow<Map<Long, ItemProgress>>(emptyMap())

    private val personal: Flow<WorkPersonal?> =
        if (account == null || requester == null) {
            flowOf(null)
        } else {
            val mine =
                combine(
                    account.hidden.observeHiddenIds(),
                    account.shelf.observeReview(workId),
                    account.shelf.observeReads(workId),
                    account.downloads.observeAll(),
                ) { hidden, review, reads, downloads ->
                    WorkPersonal(
                        hidden = workId in hidden,
                        review = review,
                        status = reads.firstOrNull()?.status,
                        downloads = downloads.filter { it.workId == workId }.associateBy { it.itemId },
                    )
                }
            combine(
                mine,
                account.folders.observeFolders(),
                account.folders.observeFoldersOf(workId),
                requester.prompt,
            ) { m, folders, inside, prompt ->
                m.copy(folders = folders.filter { !it.smart }, inFolders = inside, downloadPrompt = prompt)
            }
        }

    val state: StateFlow<WorkDetailState> =
        combine(repository.observeWork(workId), refresh, progress, personal) { work, (busy, error), progress, personal ->
            WorkDetailState(work, busy, error, progress, personal)
        }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), WorkDetailState())

    /** The screen's actions on the user's own data; null without an account. */
    val actions: WorkPersonalActions? =
        account?.let { a ->
            fun launchIt(block: suspend () -> Unit) {
                viewModelScope.launch { block() }
            }
            WorkPersonalActions(
                onHide = { launchIt { a.hidden.hide(workId) } },
                onUnhide = { launchIt { a.hidden.unhide(workId) } },
                onStatus = { s -> launchIt { a.shelf.setStatus(workId, s) } },
                onRating = { r -> launchIt { a.shelf.setRating(workId, r) } },
                onSaveReview = { rating, body, isPrivate -> launchIt { a.shelf.saveReview(workId, rating, body, isPrivate) } },
                onDownload = { item -> requester?.request(listOf(workId), onlyItem = item.id) },
                onRemoveDownload = { id -> launchIt { a.downloads.delete(id) } },
                onRetryDownload = { id -> launchIt { a.downloads.retry(id) } },
                onToggleFolder = { folder, add ->
                    launchIt { if (add) a.folders.addWorks(folder, listOf(workId)) else a.folders.removeWork(folder, workId) }
                },
                onConfirmDownload = { requester?.confirm() },
                onDismissDownload = { requester?.dismiss() },
            )
        }

    init {
        refresh()
    }

    fun refresh() {
        refresh.update { true to null }
        viewModelScope.launch {
            val error =
                try {
                    val items = repository.refreshWork(workId)
                    loadProgress(items)
                    null
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    // The server no longer shows this work to this user: what was downloaded of it goes too (ADR 0015).
                    if (e is ApiException && (e.status == 404 || e.status == 403)) account?.downloads?.onWorkGone(workId)
                    e.toLoadError()
                }
            refresh.value = false to error
        }
    }

    /** The saved position of what can be listened to or read; a failure only means no "Continue at". */
    private suspend fun loadProgress(items: List<WorkItem>) {
        val loaded = mutableMapOf<Long, ItemProgress>()
        for (item in items.filter { !it.missing && it.isOpenable() }) {
            try {
                repository.progress(item.id)?.let { loaded[item.id] = it }
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                // offline: the buttons just do not know where you were
            }
        }
        progress.value = loaded
    }
}

/** Audio, comics and the ebooks the reader opens: what has a position worth showing. */
private fun WorkItem.isOpenable() = kind == ItemKind.Audio || kind == ItemKind.Comic || kind.toBookFormat() != null
