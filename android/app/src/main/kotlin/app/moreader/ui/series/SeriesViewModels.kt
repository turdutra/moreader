package app.moreader.ui.series

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.moreader.data.download.DownloadManager
import app.moreader.data.library.SeriesSort
import app.moreader.data.model.SeriesDetail
import app.moreader.data.model.SeriesSummary
import app.moreader.data.repo.LoadError
import app.moreader.data.repo.SeriesRepository
import app.moreader.data.repo.toLoadError
import app.moreader.ui.common.RetryAfterFailure
import app.moreader.ui.downloads.DownloadPrompt
import app.moreader.ui.downloads.DownloadRequester
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.FlowPreview
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.debounce
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

data class SeriesListState(
    val query: String = "",
    val items: List<SeriesSummary> = emptyList(),
    val total: Long = 0,
    /** A page is on its way. */
    val loading: Boolean = true,
    val error: LoadError? = null,
) {
    val endReached: Boolean get() = items.size >= total
}

@OptIn(FlowPreview::class)
class SeriesListViewModel(
    private val repository: SeriesRepository,
    /** False: nothing is asked for until the list is first [shown]. */
    private var started: Boolean = true,
) : ViewModel() {
    private val _state = MutableStateFlow(SeriesListState())
    val state: StateFlow<SeriesListState> = _state
    private var job: Job? = null

    private val _serverLoads = MutableSharedFlow<Unit>(extraBufferCapacity = 1)

    /** The server answered for the list with no search. */
    val serverLoads: SharedFlow<Unit> = _serverLoads

    private val queries = MutableStateFlow("")

    private val retry = RetryAfterFailure(repository.reachability, viewModelScope)

    private var sort = SeriesSort()

    /** How far into the server's list the pages have come: not the number shown, see [load]. */
    private var fetched = 0

    private var includeHidden = false

    init {
        load(reset = true)
        viewModelScope.launch {
            repository.reachability
                ?.recoveries
                ?.drop(1)
                ?.collect { load(reset = true) }
        }
        viewModelScope.launch {
            queries
                .drop(1) // the first value is the one the initial load used
                .debounce(SEARCH_DEBOUNCE_MS)
                .map { it.trim() }
                .distinctUntilChanged()
                .collect { load(reset = true) }
        }
    }

    /** The list is on screen. */
    fun shown() {
        if (started) return
        started = true
        load(reset = true)
    }

    fun onQueryChange(value: String) {
        _state.update { it.copy(query = value) }
        queries.value = value
    }

    /** Called when the grid shows its last rows. */
    fun loadMore() {
        val s = _state.value
        if (s.loading || s.endReached || s.error != null) return
        load(reset = false)
    }

    fun retry() {
        repository.reachability?.retryNow()
        load(reset = _state.value.items.isEmpty())
    }

    /** "Show hidden" of the Series view. */
    fun setIncludeHidden(value: Boolean) {
        if (value == includeHidden) return
        includeHidden = value
        load(reset = true)
    }

    /** The order chosen for the Series view. */
    fun setSort(value: SeriesSort) {
        if (value == sort) return
        sort = value
        load(reset = true)
    }

    /** The user's choice of libraries changed: the server's list is another one now. */
    fun reload() = load(reset = true)

    private fun load(reset: Boolean) {
        if (!started) return
        retry.cancel()
        job?.cancel()
        _state.update {
            it.copy(
                loading = true,
                error = null,
                items = if (reset) emptyList() else it.items,
                total = if (reset) 0 else it.total,
            )
        }
        val offset = if (reset) 0 else fetched
        val query = _state.value.query
            .trim()
            .ifEmpty { null }
        val seen = retry.seen
        job =
            viewModelScope.launch {
                // What is stored shows at once; the server's page replaces it.
                val stored = if (reset) repository.cachedPage(query, includeHidden, sort) else null
                if (stored != null) _state.update { it.copy(items = stored.items, total = stored.total) }
                try {
                    val page = repository.page(offset, query, includeHidden = includeHidden, sort = sort)
                    fetched = offset + page.items.size
                    _state.update {
                        // The list moves between two pages (something was read or added): a series that comes again is
                        // shown once, the grid cannot show two with one id. The total then counts what is shown.
                        val before = if (offset == 0) emptyList() else it.items
                        val items = (before + page.items).distinctBy { series -> series.id }
                        val end = page.items.isEmpty() || fetched >= page.total
                        it.copy(items = items, total = if (end) items.size.toLong() else page.total, loading = false)
                    }
                    retry.succeeded()
                    if (query == null) _serverLoads.tryEmit(Unit)
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    val error = e.toLoadError()
                    // With something to show, an unreachable server is only the offline line.
                    _state.update {
                        val quiet = error == LoadError.Offline && it.items.isNotEmpty()
                        it.copy(
                            loading = false,
                            error = error.takeUnless { quiet },
                            total = if (quiet) it.items.size.toLong() else it.total,
                        )
                    }
                    if (error == LoadError.Offline) retry.later(seen) { load(reset = true) }
                }
            }
    }

    private companion object {
        const val SEARCH_DEBOUNCE_MS = 300L
    }
}

data class SeriesDetailState(
    val series: SeriesDetail? = null,
    val loading: Boolean = true,
    val error: LoadError? = null,
    /** The volume "Identify" goes through for a comic series, when this user may (ADR 0029); null: not offered. */
    val identifyWorkId: Long? = null,
)

class SeriesDetailViewModel(
    private val repository: SeriesRepository,
    private val seriesId: Long,
    downloads: DownloadManager? = null,
    /** Works only in libraries the user unticked: left out here too, before the server knows. */
    excluded: Flow<Set<Long>> = flowOf(emptySet()),
    /** The books the Library's filter leaves, for a series opened from it: only those volumes are listed. Null: all. */
    filtered: Flow<Set<Long>?> = flowOf(null),
    /** Asks the server whether this user may identify the work. */
    private val mayIdentify: suspend (workId: Long) -> Boolean = { false },
) : ViewModel() {
    private var loading: Job? = null

    private var shown = false

    private val later = RetryAfterFailure(repository.reachability, viewModelScope)

    private val _state = MutableStateFlow(SeriesDetailState())
    val state: StateFlow<SeriesDetailState> =
        combine(_state, excluded, filtered) { state, out, left ->
            val series = state.series
            if (series == null || (out.isEmpty() && left == null)) {
                state
            } else {
                val shown = series.volumes.filterNot { it.workId in out || (left != null && it.workId !in left) }
                state.copy(series = series.copy(volumes = shown))
            }
        }.stateIn(viewModelScope, SharingStarted.Eagerly, SeriesDetailState())

    private val requester = downloads?.let { DownloadRequester(it, viewModelScope) }

    /** The dialogs of "Download all" (size confirmation, result); null when idle or without downloads. */
    val downloadPrompt: StateFlow<DownloadPrompt?> = requester?.prompt ?: MutableStateFlow(null)

    /**
     * Downloads every volume that has a readable (or audio) item, after asking with the total size. The volumes go in
     * the server's series order (volume, chapter, title; specials last), which is the order they are fetched in.
     */
    fun downloadAll() {
        val works = state.value.series
            ?.volumes
            ?.filter { !it.missing }
            ?.map { it.workId }
            .orEmpty()
        if (works.isNotEmpty()) requester?.request(works)
    }

    val canDownload: Boolean get() = requester != null

    fun confirmDownload() = requester?.confirm()

    fun dismissDownload() = requester?.dismiss()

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

    /** The screen is in front: coming back to it (from Identify, or a volume) loads it again. */
    fun onShown() {
        if (shown) refresh()
        shown = true
    }

    fun refresh() {
        loading?.cancel()
        later.cancel()
        _state.update { it.copy(loading = true, error = null) }
        val seen = later.seen
        loading = viewModelScope.launch {
            repository.cachedDetail(seriesId)?.let { stored -> _state.update { it.copy(series = it.series ?: stored) } }
            try {
                val detail = repository.detail(seriesId)
                _state.update { SeriesDetailState(detail, loading = false, identifyWorkId = it.identifyWorkId) }
                later.succeeded()
                offerIdentify(detail)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                val error = e.toLoadError()
                _state.update { it.copy(loading = false, error = error.takeUnless { e -> e == LoadError.Offline && it.series != null }) }
                if (error == LoadError.Offline) later.later(seen, ::refresh)
            }
        }
    }

    private suspend fun offerIdentify(series: SeriesDetail) {
        val volume = series.volumes.firstOrNull { it.isComic } ?: return
        val may =
            try {
                mayIdentify(volume.workId)
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                return
            }
        _state.update { it.copy(identifyWorkId = volume.workId.takeIf { may }) }
    }
}
