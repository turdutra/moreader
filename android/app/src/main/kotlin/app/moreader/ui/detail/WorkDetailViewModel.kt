package app.moreader.ui.detail

import android.util.Log
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.moreader.AccountServices
import app.moreader.data.api.ApiException
import app.moreader.data.api.ProgressInfoDto
import app.moreader.data.instep.InStepEntry
import app.moreader.data.model.ItemKind
import app.moreader.data.model.ItemProgress
import app.moreader.data.model.WorkDetail
import app.moreader.data.model.WorkItem
import app.moreader.data.repo.LibraryRepository
import app.moreader.data.repo.LoadError
import app.moreader.data.repo.toLoadError
import app.moreader.data.sync.FolderException
import app.moreader.data.sync.Mark
import app.moreader.ui.common.RetryAfterFailure
import app.moreader.ui.downloads.DownloadRequester
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.Job
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.first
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
    /** What "Delete…" can delete, as the server last said (ADR 0030); empty: no such entry. */
    val deleteChoices: List<DeleteChoice> = emptyList(),
    /** The open "Delete…" dialog. */
    val deletion: Deletion? = null,
    /** Something was deleted, the screen has not said so yet. */
    val deleted: Deleted? = null,
    /** A correction of the genres and tags on its way (ADR 0036). */
    val about: AboutSave = AboutSave(),
    /** "Read from where you stopped listening" or the reverse, in the Read button's menu (ADR 0040). */
    val inStep: InStepEntry? = null,
)

data class AboutSave(
    val busy: Boolean = false,
    val error: LoadError? = null,
    /** How many were stored: the sheet closes when this grows. */
    val done: Int = 0,
)

/** The "Delete…" dialog. */
data class Deletion(
    val items: List<WorkItem>,
    val choices: List<DeleteChoice>,
    val selected: Int = 0,
    /** The files of the items that can be deleted; null while they load (nothing can be confirmed yet). */
    val files: Map<Long, List<BookFile>>? = null,
    val busy: Boolean = false,
    val error: LoadError? = null,
) {
    val choice: DeleteChoice get() = choices[selected]

    /** What the chosen items have on disk. */
    val chosenFiles: List<BookFile> get() = choice.itemIds.flatMap { files?.get(it).orEmpty() }.filterNot { it.missing }
}

data class Deleted(
    val wholeBook: Boolean,
    val title: String,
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

    /** The items as the server last listed them: only they say what may be deleted. */
    private val served = MutableStateFlow<List<WorkItem>>(emptyList())

    private val deletion = MutableStateFlow<Deletion?>(null)

    private val deleted = MutableStateFlow<Deleted?>(null)

    private val about = MutableStateFlow(AboutSave())

    private val inStep = MutableStateFlow<InStepEntry?>(null)
    private var checking: Job? = null

    /** Whether the other format's place is worth going to (ADR 0040), of a book with both. */
    fun checkInStep() {
        val port = account?.inStep ?: return
        checking?.cancel()
        checking =
            viewModelScope.launch {
                val list = items.first()
                val ebook = list.firstOrNull { it.kind == ItemKind.Epub && !it.missing }
                val both = ebook != null && list.any { it.kind == ItemKind.Audio && !it.missing }
                inStep.value = if (ebook != null && both) port.forBook(ebook.id) else null
            }
    }

    fun askInStep(itemId: Long) {
        account?.inStep?.ask(itemId)
        inStep.value = null
    }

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
                account.clippings.observeCount(workId),
            ) { m, folders, inside, prompt, clippings ->
                m.copy(folders = folders.filter { !it.smart }, inFolders = inside, downloadPrompt = prompt, clippings = clippings)
            }
        }

    private val positions = combine(progress, localProgress) { loaded, local -> loaded + local }

    val state: StateFlow<WorkDetailState> =
        combine(
            combine(repository.observeWork(workId), refresh, positions, personal, files) {
                work,
                (busy, error),
                progress,
                personal,
                files,
                ->
                WorkDetailState(work, busy, error, progress, personal, files)
            },
            served,
            deletion,
            deleted,
            about,
        ) { page, items, dialog, done, saving ->
            page.copy(deleteChoices = deleteChoices(items), deletion = dialog, deleted = done, about = saving)
        }.combine(inStep) { page, entry -> page.copy(inStep = entry) }
            .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), WorkDetailState())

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
                    launchIt {
                        try {
                            if (add) a.folders.addWorks(folder, listOf(workId)) else a.folders.removeWork(folder, workId)
                        } catch (e: FolderException) {
                            // Removed or changed on another device a moment ago: the list of folders on screen says so.
                            Log.w("WorkDetail", "the folder cannot take the change", e)
                        }
                    }
                },
                onNewShelf = { name ->
                    launchIt {
                        try {
                            a.folders.createShelf(name, listOf(workId))
                        } catch (e: FolderException) {
                            // The sheet only sends a name; one that is too long is left as it was typed.
                            Log.w("WorkDetail", "the shelf was not made", e)
                        }
                    }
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

    private val later = RetryAfterFailure(repository.reachability, viewModelScope)

    init {
        refresh()
        viewModelScope.launch {
            // On a tablet the page of every book tapped lives on beside the list. When the server is back only the one
            // on screen asks it again; the others do when they are shown.
            val shown = refresh.subscriptionCount.map { it > 0 }.distinctUntilChanged()
            repository.reachability?.recoveries?.drop(1)?.collectLatest {
                shown.first { it }
                refresh()
            }
        }
    }

    /** "Retry": try the server at once. */
    fun retry() {
        repository.reachability?.retryNow()
        refresh()
    }

    fun refresh() {
        later.cancel()
        refresh.update { true to null }
        val seen = later.seen
        viewModelScope.launch {
            repository.restoreFromDownload(workId)
            val error =
                try {
                    val items = repository.refreshWork(workId)
                    served.value = items
                    coroutineScope {
                        launch { loadProgress(items) }
                        launch { loadFiles(items) }
                    }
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

    /** Sends what changed of the genres and tags; [asFound] hands both back to the automatic ones. Online only. */
    fun saveAbout(
        genres: List<String>?,
        tags: List<String>?,
        asFound: Boolean = false,
    ) {
        if (about.value.busy) return
        if (genres == null && tags == null && !asFound) {
            about.update { AboutSave(done = it.done + 1) }
            return
        }
        about.update { AboutSave(busy = true, done = it.done) }
        viewModelScope.launch {
            try {
                repository.correctAbout(workId, genres, tags, asFound)
                about.update { AboutSave(done = it.done + 1) }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                about.update { AboutSave(error = e.toLoadError(), done = it.done) }
            }
        }
    }

    /** Opens "Delete…" and lists the files it is about. */
    fun askDelete() {
        val items = served.value
        val choices = deleteChoices(items)
        if (choices.isEmpty()) return
        val dialog = Deletion(items, choices)
        deletion.value = dialog
        viewModelScope.launch {
            try {
                val listed =
                    items.filter { it.deletable }.associate { item ->
                        item.id to repository.files(item.id).map { BookFile(it.path, it.size, it.missing, it.durationS) }
                    }
                deletion.update { it?.copy(files = listed) }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                deletion.update { it?.copy(error = e.toLoadError()) }
            }
        }
    }

    fun chooseDelete(index: Int) {
        deletion.update { if (it == null || it.busy || index !in it.choices.indices) it else it.copy(selected = index) }
    }

    fun dismissDelete() {
        deletion.update { if (it?.busy == true) it else null }
    }

    fun confirmDelete() {
        val dialog = deletion.value ?: return
        if (dialog.busy || dialog.files == null) return
        deletion.value = dialog.copy(busy = true, error = null)
        val choice = dialog.choice
        viewModelScope.launch {
            try {
                val title =
                    repository
                        .observeWork(workId)
                        .first()
                        ?.summary
                        ?.title
                        .orEmpty()
                repository.deleteItems(choice.itemIds)
                // Copies on this phone are dealt with as on every phone (ADR 0030); what fails now is done at a sync.
                try {
                    account?.downloads?.checkDeleted(choice.itemIds)
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    Log.w("WorkDetail", "the copies stay for the next check", e)
                }
                served.update { list -> list.filterNot { it.id in choice.itemIds } }
                if (choice.wholeBook) repository.forgetWork(workId)
                deletion.value = null
                deleted.value = Deleted(choice.wholeBook, title)
                if (!choice.wholeBook) refresh()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                deletion.update { it?.copy(busy = false, error = e.toLoadError()) }
            }
        }
    }

    /** The screen has said that something was deleted. */
    fun deletedShown() {
        deleted.value = null
    }

    /** The saved position of what can be listened to or read; a failure only means no "Continue at". */
    private suspend fun loadProgress(items: List<WorkItem>) {
        progress.value = ofEach(items.filter { !it.missing && it.isOpenable() }) { repository.progress(it.id) }
    }

    /** Sizes and names of the files; offline there are none, and the menus show no size. */
    private suspend fun loadFiles(items: List<WorkItem>) {
        files.value =
            ofEach(items) { item -> repository.files(item.id).map { BookFile(it.path, it.size, it.missing, it.durationS) } }
    }

    /** Asks about all [items] at once; one that cannot be had (offline) is left out. */
    private suspend fun <T : Any> ofEach(
        items: List<WorkItem>,
        ask: suspend (WorkItem) -> T?,
    ): Map<Long, T> =
        coroutineScope {
            items
                .map { item ->
                    async {
                        try {
                            ask(item)?.let { item.id to it }
                        } catch (e: CancellationException) {
                            throw e
                        } catch (_: Exception) {
                            null
                        }
                    }
                }.awaitAll()
                .filterNotNull()
                .toMap()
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
