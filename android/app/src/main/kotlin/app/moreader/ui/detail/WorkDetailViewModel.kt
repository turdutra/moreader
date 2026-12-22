package app.moreader.ui.detail

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.moreader.AccountServices
import app.moreader.data.api.ApiException
import app.moreader.data.api.ProgressInfoDto
import app.moreader.data.model.ItemKind
import app.moreader.data.model.ItemProgress
import app.moreader.data.model.WorkDetail
import app.moreader.data.model.WorkItem
import app.moreader.data.repo.LibraryRepository
import app.moreader.data.repo.LoadError
import app.moreader.data.repo.toLoadError
import app.moreader.data.sync.Mark
import app.moreader.ui.common.RetryAfterFailure
import app.moreader.ui.downloads.DownloadRequester
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.intOrNull

data class WorkDetailState(
    /** From the cache: what was loaded before shows at once, the refresh then updates it. */
    val work: WorkDetail? = null,
    val refreshing: Boolean = true,
    val error: LoadError? = null,
    /** The saved position of the audio, comic and ebook items, by item id (empty while offline or never opened). */
    val progress: Map<Long, ItemProgress> = emptyMap(),
    /** The user's own data about the work (status, rating, hidden, downloads, folders); null where there is no account. */
    val personal: WorkPersonal? = null,
    /** The files of the items, by item id, once the server has listed them (sizes and the file details). */
    val files: Map<Long, List<BookFile>> = emptyMap(),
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

    private val files = MutableStateFlow<Map<Long, List<BookFile>>>(emptyMap())

    /** The items of the work, from the cache. */
    private val items = repository.observeWork(workId).map { it?.items.orEmpty() }.distinctUntilChanged()

    /** The positions in Room: what was just read or listened to shows without asking the server again. */
    @OptIn(ExperimentalCoroutinesApi::class)
    private val localProgress: Flow<Map<Long, ItemProgress>> =
        if (account == null) {
            flowOf(emptyMap())
        } else {
            items.flatMapLatest { list ->
                mapOfFlows(list.map { it.id }) { id -> account.progress.observe(id).map { it?.toItemProgress() } }
            }
        }

    @OptIn(ExperimentalCoroutinesApi::class)
    private val marks: Flow<Map<Long, List<Mark>>> =
        if (account == null) {
            flowOf(emptyMap())
        } else {
            items.flatMapLatest { list ->
                mapOfFlows(list.map { it.id }) { id -> account.annotations.observe(id) }
            }
        }

    private val personal: Flow<WorkPersonal?> =
        if (account == null || requester == null) {
            flowOf(null)
        } else {
            val review =
                combine(account.shelf.observeReview(workId), account.shelf.observeReviewKnown(workId)) { r, known -> r to known }
            val reads =
                combine(account.shelf.observeReads(workId), account.shelf.observeReadsKnown(workId)) { r, known -> r to known }
            val mine =
                combine(
                    account.hidden.observeHiddenIds(),
                    review,
                    reads,
                    account.downloads.observeAll(),
                    marks,
                ) { hidden, (myReview, reviewKnown), (myReads, readsKnown), downloads, marks ->
                    WorkPersonal(
                        hidden = workId in hidden,
                        review = myReview,
                        status = myReads.firstOrNull()?.status,
                        downloads = downloads.filter { it.workId == workId }.associateBy { it.itemId },
                        reads = myReads,
                        marks = marks,
                        reviewKnown = reviewKnown,
                        readsKnown = readsKnown,
                    )
                }
            combine(
                mine,
                account.folders.observeFolders(),
                account.folders.observeFoldersOf(workId),
                requester.prompt,
                account.clippings
                    .observeAll()
                    .map { all -> all.count { it.workId == workId } }
                    .distinctUntilChanged(),
            ) { m, folders, inside, prompt, clippings ->
                m.copy(folders = folders.filter { !it.smart }, inFolders = inside, downloadPrompt = prompt, clippings = clippings)
            }
        }

    private val positions = combine(progress, localProgress) { loaded, local -> loaded + local }

    val state: StateFlow<WorkDetailState> =
        combine(repository.observeWork(workId), refresh, positions, personal, files) { work, (busy, error), progress, personal, files ->
            WorkDetailState(work, busy, error, progress, personal, files)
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
                onSaveReview = { rating, body -> launchIt { a.shelf.saveReview(workId, rating, body) } },
                onDownload = { item -> requester?.request(listOf(workId), onlyItem = item.id) },
                onRemoveDownload = { id -> launchIt { a.downloads.delete(id) } },
                onRetryDownload = { id -> launchIt { a.downloads.retry(id) } },
                onToggleFolder = { folder, add ->
                    launchIt { if (add) a.folders.addWorks(folder, listOf(workId)) else a.folders.removeWork(folder, workId) }
                },
                onConfirmDownload = { requester?.confirm() },
                onDismissDownload = { requester?.dismiss() },
                onSaveRead = { id, draft ->
                    launchIt { if (id == null) a.shelf.addRead(workId, draft) else a.shelf.updateRead(id, draft) }
                },
                onDeleteRead = { id -> launchIt { a.shelf.deleteRead(id) } },
                onDeleteMark = { item, mark ->
                    // Comic page bookmarks have their own routes.
                    launchIt { if (item.kind == ItemKind.Comic) a.bookmarks.remove(mark) else a.annotations.remove(mark) }
                },
            )
        }

    init {
        refresh()
        viewModelScope.launch {
            repository.reachability
                ?.recoveries
                ?.drop(1)
                ?.collect { refresh() }
        }
    }

    /** "Retry": try the server at once. */
    fun retry() {
        repository.reachability?.retryNow()
        refresh()
    }

    private val later = RetryAfterFailure(repository.reachability, viewModelScope)

    fun refresh() {
        later.cancel()
        refresh.update { true to null }
        val seen = later.seen
        viewModelScope.launch {
            repository.restoreFromDownload(workId)
            val error =
                try {
                    val items = repository.refreshWork(workId)
                    loadProgress(items)
                    loadFiles(items)
                    null
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    // The server no longer shows this work to this user: what was downloaded of it goes too (ADR 0015).
                    if (e is ApiException && (e.status == 404 || e.status == 403)) account?.downloads?.onWorkGone(workId)
                    e.toLoadError()
                }
            refresh.value = false to error
            if (error == LoadError.Offline) later.later(seen, ::refresh) else later.succeeded()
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

    /** Sizes and names of the files; offline there are none, and the menus show no size. */
    private suspend fun loadFiles(items: List<WorkItem>) {
        val loaded = mutableMapOf<Long, List<BookFile>>()
        for (item in items) {
            try {
                loaded[item.id] = repository.files(item.id).map { BookFile(it.path, it.size, it.missing, it.durationS) }
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                // offline
            }
        }
        files.value = loaded
    }
}

private fun ProgressInfoDto.toItemProgress() =
    ItemProgress(
        percent = percent,
        positionSeconds = positionS,
        page = (locator["page"] as? JsonPrimitive)?.intOrNull,
        updatedAt = updatedAt,
    )

/** The latest value of each id's flow, as a map without the nulls. */
private fun <T : Any> mapOfFlows(
    ids: List<Long>,
    flow: (Long) -> Flow<T?>,
): Flow<Map<Long, T>> =
    if (ids.isEmpty()) {
        flowOf(emptyMap())
    } else {
        combine(ids.map { id -> flow(id).map { id to it } }) { pairs ->
            pairs.mapNotNull { (id, value) -> value?.let { id to it } }.toMap()
        }
    }
