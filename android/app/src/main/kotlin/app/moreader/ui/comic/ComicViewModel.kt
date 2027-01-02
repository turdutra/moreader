package app.moreader.ui.comic

import android.util.Log
import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.moreader.ahead.NextVolumeAhead
import app.moreader.ahead.PreparedVolume
import app.moreader.audio.ProgressBodies
import app.moreader.audio.ProgressSaver
import app.moreader.comic.ApiPageSource
import app.moreader.comic.ComicSettingsStore
import app.moreader.comic.KnownComic
import app.moreader.comic.KnownComics
import app.moreader.comic.LocalPageSource
import app.moreader.data.api.ApiException
import app.moreader.data.api.MoreaderApi
import app.moreader.data.api.PageChangeDto
import app.moreader.data.api.ProgressInfoDto
import app.moreader.data.api.WorkDetailDto
import app.moreader.data.download.DownloadManifest
import app.moreader.data.download.LocalDownloads
import app.moreader.data.model.ReadingDirection
import app.moreader.data.model.SeriesDetail
import app.moreader.data.reading.ReadingTimer
import app.moreader.data.reading.TrackedPage
import app.moreader.data.repo.LoadError
import app.moreader.data.repo.SeriesOrder
import app.moreader.data.repo.SeriesRepository
import app.moreader.data.repo.toLoadError
import app.moreader.data.sync.Bookmark
import app.moreader.data.sync.BookmarkRepository
import app.moreader.data.sync.ProgressStore
import app.moreader.feature.comic.ComicSettings
import app.moreader.feature.comic.ComicWindow
import app.moreader.feature.comic.PageSource
import app.moreader.feature.comic.ordinalIn
import app.moreader.feature.comic.storedPage
import app.moreader.feature.comic.unhiddenPages
import app.moreader.feature.reader.prefs.ReaderPrefsStore
import app.moreader.marks.mark
import app.moreader.marks.timed
import app.moreader.ui.common.TimeLeft
import app.moreader.ui.reader.PLACE_KEPT
import app.moreader.ui.reader.VISIT_OVER
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.cancel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.job
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonPrimitive
import java.io.File

/** The volume after this one in the series, for the "Next" card at the end. */
data class NextVolume(
    val workId: Long,
    val itemId: Long,
    val title: String,
    val volumeNumber: Double?,
    val chapterNumber: Double?,
)

data class ComicReady(
    val title: String,
    val source: PageSource,
    val settings: ComicSettings,
    /** 1-based. */
    val startPage: Int,
    val next: NextVolume?,
    /** Grows when the reader is told to jump: it is rebuilt at [startPage]. */
    val jumps: Int = 0,
)

/** Hiding a page (ADR 0039 slice 13): the question, what was done (to take it back), or why not. */
sealed interface Hiding {
    data class Ask(
        val page: Int,
        val change: PageChangeDto,
    ) : Hiding

    data class Done(
        val page: Int,
    ) : Hiding

    data class Failed(
        val error: LoadError,
    ) : Hiding
}

/** A later place another device saved, offered while reading. */
data class NewerPage(
    val page: Int,
    val percent: Double,
    val deviceName: String?,
    val updatedAt: Long,
)

sealed interface ComicLoadState {
    data object Loading : ComicLoadState

    data class Failed(
        val error: LoadError,
    ) : ComicLoadState

    data class Ready(
        val comic: ComicReady,
    ) : ComicLoadState
}

/**
 * Opens a comic: the item and its work (title, series, reading direction), the saved page, the
 * series' remembered reader settings and the volume that follows. What this phone keeps of it shows at once and the
 * server is asked afterwards (ADR 0035). Progress goes to the server
 * through a [ProgressSaver] on [saveScope], which outlives this screen so the last page is stored
 * even when the reader closes at once; a 409 (another device is further) leaves the server's row alone.
 */
class ComicViewModel(
    private val api: MoreaderApi,
    private val series: SeriesRepository,
    private val settingsStore: ComicSettingsStore,
    private val saveScope: CoroutineScope,
    private val itemId: Long,
    private val clock: () -> Long = System::currentTimeMillis,
    /** Positions through Room and the outbox (offline first); null: straight to the API. */
    private val progress: ProgressStore? = null,
    /** Comics downloaded for offline reading: opened from there. */
    private val downloads: LocalDownloads? = null,
    /** What is kept of comics whose books were looked at here; null: the server is always waited for. */
    private val known: KnownComics? = null,
    /** Page bookmarks, offline first; null: the reader has none. */
    private val bookmarkStore: BookmarkRepository? = null,
    /**
     * Opened at a clipping: its page (1-based). A visit: the saved place is not overwritten by it, until the user
     * turns to another page.
     */
    private val visit: (suspend () -> Int?)? = null,
    /** Times what is read (ADR 0039); null where nothing is counted. */
    private val reading: ReadingTimer? = null,
    /** Where the switch "Show time left" is kept. */
    private val prefsStore: ReaderPrefsStore? = null,
    /** Makes the volume that follows ready near the end of this one; null: it is not. */
    private val nextVolume: NextVolumeAhead? = null,
    /** "Just look" (ADR 0039): nothing is kept, until [keepPlace]. */
    look: Boolean = false,
    /** A place up to this second is of an earlier reading (the "Next" of Continue): the comic opens at its first page. */
    private val since: Long = 0,
    /** What outlives the process: how the comic was opened ([look], [visit]) is asked again when Android made the screen anew. */
    private val handle: SavedStateHandle? = null,
) : ViewModel() {
    private val _looking = MutableStateFlow(look && handle?.get<Boolean>(PLACE_KEPT) != true)
    val looking: StateFlow<Boolean> = _looking

    /** "Keep this place": a normal reading from the page that is shown. */
    fun keepPlace() {
        if (!_looking.value) return
        _looking.value = false
        handle?.set(PLACE_KEPT, true)
        moved = true
        saveScope.launch { progress?.startReading(itemId) }
        if (shownPage > 0 && shownPages > 0) {
            saver.offer(ProgressBodies.comic(shownPage, shownPages, clock() / 1000, fractionOf(shownPage, shownPages)))
        }
    }

    /** What the reader is shown in, for the pages of the next volume. */
    var window: ComicWindow? = null

    private var pageCount = 0

    /** Which pages are hidden, by number (ADR 0039 slice 13); empty until the list is there. */
    private var hidden: List<Boolean> = emptyList()

    /** The pages there are to turn through. */
    private fun unhidden(): List<Int> = unhiddenPages(hidden)

    private val _mayHide = MutableStateFlow(false)

    /** Whether this user may hide pages of this comic (ADR 0022). */
    val mayHide: StateFlow<Boolean> = _mayHide

    private val _hiding = MutableStateFlow<Hiding?>(null)

    /** What is asked or said about hiding a page; null: nothing. */
    val hiding: StateFlow<Hiding?> = _hiding

    fun onPages(pages: List<Boolean>) {
        hidden = pages
    }

    /** "Hide this page": first how many comics have it. */
    fun askToHide(index: Int) {
        viewModelScope.launch {
            _hiding.value =
                try {
                    Hiding.Ask(index, api.hidePage(itemId, index, dryRun = true))
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    Hiding.Failed(e.toLoadError())
                }
        }
    }

    /** Hides or shows page [index]; the reader is then built again with the new list. */
    fun setHidden(
        index: Int,
        hide: Boolean,
    ) {
        _hiding.value = null
        viewModelScope.launch {
            try {
                if (hide) api.hidePage(itemId, index) else api.showPage(itemId, index)
                reloadPages()
                _hiding.value = if (hide) Hiding.Done(index) else null
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                _hiding.value = Hiding.Failed(e.toLoadError())
            }
        }
    }

    fun dismissHiding() {
        _hiding.value = null
    }

    private suspend fun reloadPages() {
        val source =
            if ((_state.value as? ComicLoadState.Ready)?.comic?.source is LocalPageSource) {
                val dir = downloads?.directory(itemId) ?: return
                val manifest = downloads.refreshPages(itemId) ?: return
                LocalPageSource(dir, manifest.pages)
            } else {
                ApiPageSource(api, itemId).also { it.list() }
            }
        _state.update {
            if (it is ComicLoadState.Ready) {
                ComicLoadState.Ready(it.comic.copy(source = source, startPage = shownPage, jumps = it.comic.jumps + 1))
            } else {
                it
            }
        }
    }

    /** How far [page] (1-based) of [pages] is, among the pages that are not hidden. */
    private fun fractionOf(
        page: Int,
        pages: Int,
    ): Double = if (hidden.size == pages) storedPage(hidden, page - 1).fraction else page.toDouble() / pages

    /** The first and last page on screen and the page count, all among the pages that are not hidden. */
    private val screen = MutableStateFlow<Triple<Int, Int, Int>?>(null)

    val showTimeLeft: StateFlow<Boolean> =
        (prefsStore?.prefs?.map { it.showTimeLeft } ?: flowOf(true)).stateIn(viewModelScope, SharingStarted.Eagerly, true)

    val timeLeft: StateFlow<TimeLeft?> =
        combine(screen, reading?.perPage ?: flowOf(null), showTimeLeft) { shown, perPage, show ->
            if (shown == null || perPage == null || !show) {
                null
            } else {
                TimeLeft(null, (shown.third - shown.second) * perPage)
            }
        }.stateIn(viewModelScope, SharingStarted.Eagerly, null)

    fun setShowTimeLeft(on: Boolean) {
        viewModelScope.launch { prefsStore?.update { it.copy(showTimeLeft = on) } }
    }

    /** The pages [first] to [last] (1-based) of [count] are on screen. */
    fun onScreen(
        first: Int,
        last: Int,
        count: Int,
    ) {
        val before = screen.value
        val spot = visiting
        val onSpot = spot != null && spot in first..last
        var from = first
        var to = last
        var of = count
        if (hidden.size == count) {
            val kept = unhidden()
            from = ordinalIn(kept, first - 1)
            to = ordinalIn(kept, last - 1)
            of = kept.size
        }
        screen.value = Triple(from, to, of)
        val timer = reading ?: return
        if (_looking.value) return
        if (onSpot) {
            timer.leave()
            return
        }
        // The page next to the one before was turned to; anywhere else was jumped to.
        val turned = before != null && (from == before.second + 1 || to == before.first - 1)
        timer.page(viewModelScope, TrackedPage("$first-$last", pages = to - from + 1), turned)
    }

    fun readingHidden() {
        reading?.hide()
    }

    fun readingShown() {
        if (!_looking.value) reading?.show(viewModelScope)
    }

    override fun onCleared() {
        reading?.leave()
    }

    /** The page of the clipping while visiting, else null. */
    private var visiting: Int? = null
    private var visited = handle?.get<Boolean>(VISIT_OVER) == true

    /** The page (1-based) of the clipping that is being looked at, else null. */
    val visitedPage: Int? get() = visiting

    /** It turned out to be in another book than this phone knew, and was opened again: once, or it could go round in circles. */
    private var reopened = false

    private val _returnPage = MutableStateFlow<Int?>(null)

    /** While visiting: the page (1-based) the user is really on. */
    val returnPage: StateFlow<Int?> = _returnPage

    /** "Back to where I was", or the user turned a page: what is shown from now is where they are. */
    fun endVisit() {
        if (visiting != null) {
            visited = true
            handle?.set(VISIT_OVER, true)
        }
        visiting = null
        _returnPage.value = null
    }

    private val _state = MutableStateFlow<ComicLoadState>(ComicLoadState.Loading)
    val state: StateFlow<ComicLoadState> = _state

    private val saver =
        ProgressSaver(
            scope = saveScope,
            sink = { body -> if (progress != null) progress.keep(itemId, body) else api.putProgress(itemId, body) },
            settle = { progress?.settle(itemId) },
            // The reader already debounces (2 s): every report is stored at once.
            intervalMs = 0,
            retryMs = RETRY_MS,
            clock = clock,
            // Another device is further: the page is on the phone, the send waits for the answer.
            onStale = { viewModelScope.launch { offer(it) } },
        )
    private var settingsKey: String? = null

    private val _newer = MutableStateFlow<NewerPage?>(null)

    /** Another device is further on: the reader asks whether to jump. */
    val newer: StateFlow<NewerPage?> = _newer

    private var offered: ProgressInfoDto? = null
    private var dismissed = false

    /** The page it opened at, and whether the user went anywhere from there: opening is not reading. */
    private var openedPage = 0
    private var shownPage = 0
    private var shownPages = 0
    private var moved = false
    private var watching: Job? = null

    /** A page is on screen: the comic can be read, whatever a request meets now. */
    private val pageShown = MutableStateFlow(false)

    /** What is asked of the server beside the opening, or after it. */
    private var asks = questions()

    /** Set when the comic opened from the device: its stored place, to ask the server about afterwards. */
    private var opened: StoredPlace? = null

    private class StoredPlace(
        val row: ProgressInfoDto?,
    )

    /** Set when the volume that follows is the stored series' word: the series and this comic's work, to ask again. */
    private var seriesToAsk: Pair<Long, Long>? = null

    init {
        load()
    }

    fun load() {
        _state.value = ComicLoadState.Loading
        // What an earlier try is still told says nothing about this one.
        asks.cancel()
        asks = questions()
        pageShown.value = false
        opened = null
        seriesToAsk = null
        mark { "comic.load item=$itemId" }
        viewModelScope.launch {
            try {
                val comic = open()
                mark { "comic.ready item=$itemId page=${comic.startPage} local=${opened != null}" }
                openedPage = comic.startPage
                shownPage = comic.startPage
                nearTheEnd(comic.startPage)
                moved = false
                _state.value = ComicLoadState.Ready(comic)
                // Looking keeps nothing, so nothing is asked about another device's place.
                if (!_looking.value) opened?.let { refreshLocal(it.row) }
                seriesToAsk?.let { (seriesId, workId) ->
                    asks.launch {
                        afterThePage()
                        refreshNext(seriesId, workId)
                    }
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                _state.value = ComicLoadState.Failed(e.toLoadError())
            }
        }
    }

    /** The bookmarked pages (1-based) of this comic, in page order. */
    val bookmarks: Flow<List<Bookmark>> = bookmarkStore?.observe(itemId) ?: flowOf(emptyList())

    val hasBookmarks: Boolean get() = bookmarkStore != null

    /**
     * Adds a bookmark on [page] (1-based), or removes the one there. The write runs on [saveScope] (it outlives the
     * screen); the returned job lets a caller (a test) wait for it. Null when this reader has no bookmarks.
     */
    fun toggleBookmark(
        page: Int,
        pages: Int,
    ): Job? {
        val store = bookmarkStore ?: return null
        return saveScope.launch { store.toggle(itemId, page, pages) }
    }

    /** Reading begins from the stored row; not while only looking. */
    private suspend fun begin(): ProgressInfoDto? = if (_looking.value) progress?.local(itemId) else progress?.startReading(itemId)

    private suspend fun savedPosition(): ProgressInfoDto? =
        runCatching { if (progress == null) api.progress(itemId) else progress.get(itemId) }
            .onFailure { if (it is CancellationException) throw it }
            .getOrNull()

    private suspend fun open(): ComicReady {
        val spot = if (visited) null else visit?.invoke()
        visiting = spot
        val dir = downloads?.directory(itemId)
        val manifest = if (dir != null) downloads?.manifest(itemId)?.takeIf { it.kind == "comic" && it.pages.isNotEmpty() } else null
        if (manifest != null && dir != null) return openLocal(manifest, dir, spot)
        nextVolume?.take(itemId)?.let { return openPrepared(it, spot) }
        // Without the server there are no pages to show: then it is asked first, and the screen says that it is away.
        val here = if (series.reachability?.online?.value == false) null else known?.find(itemId)
        return here?.let { openKnown(it, spot) } ?: openRemote(spot)
    }

    /** Got ready while the volume before was read: nothing is waited for, and a later place of another device is offered. */
    private suspend fun openPrepared(
        prepared: PreparedVolume,
        spot: Int?,
    ): ComicReady {
        val work = prepared.work
        _mayHide.value = work.canIdentify
        val row = begin()
        if (spot != null) _returnPage.value = startPage(row).takeIf { row != null }
        val seriesDetail = work.series?.let { series.cachedDetail(it.id) }
        val key = ComicSettingsStore.key(work.series?.id, work.id)
        settingsKey = key
        val own = settingsStore.load(key)
        val page = (spot ?: startPage(row, since)).coerceAtMost(prepared.pages.size)
        pageCount = prepared.pages.size
        opened = StoredPlace(row)
        seriesToAsk = work.series?.let { it.id to work.id }
        val source = ApiPageSource(api, itemId).apply { have(prepared.pages) }
        closeWhenAway()
        asks.launch { keep(work) }
        return ComicReady(
            title = work.title,
            source = source,
            settings = own ?: settingsStore.start(work.readingDirection ?: seriesDetail?.readingDirection),
            startPage = page,
            next = seriesDetail?.let { nextOf(it, work.id) },
        )
    }

    /**
     * From what this phone keeps of a comic that was looked at and read here before: its page is asked for at once, not
     * after three or four answers. As with a downloaded comic the server is asked meanwhile, and a later place of another
     * device is offered. Null when the phone does not know enough: no place (the server may have one), or one beyond the
     * pages that were counted.
     */
    private suspend fun openKnown(
        comic: KnownComic,
        spot: Int?,
    ): ComicReady? {
        val pages = comic.pages ?: return null
        val local = progress?.local(itemId) ?: return null
        val page = spot ?: startPage(local, since)
        if (page > pages) return null
        pageCount = pages
        val row = timed({ "comic.begin" }) { begin() }
        if (spot != null) _returnPage.value = startPage(row).takeIf { row != null }
        val seriesDetail = comic.seriesId?.let { series.cachedDetail(it) }
        val key = ComicSettingsStore.key(comic.seriesId, comic.workId)
        settingsKey = key
        val own = timed({ "comic.settings" }) { settingsStore.load(key) }
        val direction = comic.readingDirection ?: seriesDetail?.readingDirection
        opened = StoredPlace(row)
        seriesToAsk = comic.seriesId?.let { it to comic.workId }
        val source = ApiPageSource(api, itemId).apply { expect(pages, page) }
        closeWhenAway()
        askList(source)
        askWork(comic.workId, direction, follow = own == null)
        return ComicReady(
            title = comic.title,
            source = source,
            settings = own ?: settingsStore.start(direction),
            startPage = page,
            next = seriesDetail?.let { nextOf(it, comic.workId) },
        )
    }

    /**
     * What the page on screen does not need waits for it: to list the pages the server opens the archive, as it does for
     * the page itself, and everything shares one line. Not for ever: the page may be slow, or not to be had.
     */
    private suspend fun afterThePage() {
        withTimeoutOrNull(PAGE_FIRST_MS) { pageShown.first { it } }
    }

    /** For one opening: trying again ends what the one before still asks. */
    private fun questions() = CoroutineScope(viewModelScope.coroutineContext + SupervisorJob(viewModelScope.coroutineContext.job))

    /** Asks for the page list; the reader takes it from [source] when it is there. */
    private fun askList(source: ApiPageSource) {
        asks.launch {
            afterThePage()
            try {
                recount(source.list().size)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                refused(e)
            }
        }
    }

    /**
     * The comic has another number of [pages] than was counted when its book was looked at. A place that was saved meanwhile
     * is said again: page 100 of 100 is a comic that was finished, and the next opening begins it anew.
     */
    private fun recount(pages: Int) {
        pageCount = pages
        nearTheEnd(shownPage)
        if (moved && shownPages != pages && shownPage <= pages) onPage(shownPage, pages)
    }

    /** With [END_PAGES] pages left the next volume is made ready, after the page on screen. */
    private fun nearTheEnd(page: Int) {
        val ahead = nextVolume ?: return
        val size = window ?: return
        val left = if (hidden.size == pageCount) unhidden().let { it.size - ordinalIn(it, page - 1) } else pageCount - page
        if (pageCount <= 0 || left > END_PAGES) return
        asks.launch {
            afterThePage()
            val next = (_state.value as? ComicLoadState.Ready)?.comic?.next ?: return@launch
            ahead.prepare(next.workId, next.itemId, size)
        }
    }

    /** The question about the place tells first that the server is away: with nothing to see the comic closes and says so. */
    private fun closeWhenAway() {
        val server = series.reachability ?: return
        asks.launch {
            combine(server.online, pageShown) { online, shown -> !online || shown }.first { it }
            if (!pageShown.value) close(LoadError.Offline)
        }
    }

    private fun close(why: LoadError) = _state.update { if (it is ComicLoadState.Ready) ComicLoadState.Failed(why) else it }

    /**
     * What the server says about the book now, kept for the next time. When the item belongs to another book than [workId] by
     * now, the title, the series and what follows are that one's: it is opened again as what it is. To [follow]: nobody has
     * chosen how to read the series, so a direction other than [was] is taken over, unless a page is on screen already.
     */
    private fun askWork(
        workId: Long,
        was: ReadingDirection?,
        follow: Boolean,
    ) {
        asks.launch {
            afterThePage()
            val work =
                try {
                    askedWork()
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    refused(e)
                    return@launch
                }
            _mayHide.value = work.canIdentify
            keep(work)
            if (work.id != workId && !reopened) {
                reopened = true
                load()
                return@launch
            }
            val now = work.readingDirection ?: return@launch
            if (!follow || now == was || moved || pageShown.value) return@launch
            val chosen = settingsStore.start(now)
            _state.update { if (it is ComicLoadState.Ready) ComicLoadState.Ready(it.comic.copy(settings = chosen)) else it }
        }
    }

    /** The book of this item. What the phone knows of it saves a question, unless the item is in another book by now. */
    private suspend fun askedWork(): WorkDetailDto {
        val stored = known?.workOf(itemId)
        if (stored != null) {
            val work =
                try {
                    api.work(stored)
                } catch (e: ApiException) {
                    if (e.status != 404) throw e
                    null
                }
            if (work != null && work.items.any { it.id == itemId }) return work
        }
        return api.work(api.item(itemId).workId)
    }

    /** For the next opening; that it cannot be kept (a full phone) is no reason not to read. */
    private suspend fun keep(work: WorkDetailDto) {
        try {
            known?.keep(work)
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            Log.w("ComicViewModel", "the book is not kept", e)
        }
    }

    /**
     * A comic that is open already meets an answer that it should not be: it is not this user's any more, its file is
     * gone, or it is none. Then it closes. Anything else the page says itself, if it cannot be had; whether the server is
     * away is for [closeWhenAway] to tell, as one that is only slow is waited for.
     */
    private fun refused(why: Exception) {
        if (why is ApiException && why.status in setOf(401, 403, 404, 422)) close(why.toLoadError())
    }

    /** The reader has a page on screen. */
    fun onPageShown() {
        pageShown.value = true
    }

    /** What needs no other answer first is asked for together: every wait in a row is one more before the first page. */
    private suspend fun openRemote(spot: Int?): ComicReady =
        coroutineScope {
            val source = ApiPageSource(api, itemId)
            val saved =
                async {
                    timed({ "comic.position" }) { savedPosition() }.also { timed({ "comic.begin" }) { begin() } }
                }
            val work = timed({ "comic.work" }) { askedWork() }
            _mayHide.value = work.canIdentify
            viewModelScope.launch { keep(work) }
            val row = saved.await()
            if (spot != null) _returnPage.value = startPage(row).takeIf { row != null }
            val key = ComicSettingsStore.key(work.series?.id, work.id)
            settingsKey = key
            val own = timed({ "comic.settings" }) { settingsStore.load(key) }
            // As stored from an earlier visit; what the server says now follows once the comic is open. It is only waited
            // for when nothing else says how the comic is read.
            val stored = work.series?.let { series.cachedDetail(it.id) }
            val seriesDetail =
                if (stored == null && own == null && work.readingDirection == null) {
                    work.series?.let {
                        runCatching { timed({ "comic.series" }) { series.detail(it.id) } }
                            .onFailure { e ->
                                if (e is CancellationException) throw e
                            }.getOrNull()
                    }
                } else {
                    seriesToAsk = work.series?.let { it.id to work.id }
                    stored
                }
            val page = spot ?: startPage(row, since)
            // With the number of pages the list can wait; without, the reader asks for it and says so when it fails.
            val item = work.items.firstOrNull { it.id == itemId }
            pageCount = item?.pages?.toInt() ?: 0
            source.expect(item?.pages?.toInt(), page)
            askList(source)
            ComicReady(
                title = work.title,
                source = source,
                settings = own ?: settingsStore.start(work.readingDirection ?: seriesDetail?.readingDirection),
                startPage = page,
                next = seriesDetail?.let { nextOf(it, work.id) },
            )
        }

    private fun nextOf(
        series: SeriesDetail,
        workId: Long,
    ) = SeriesOrder
        .nextAfter(
            series.volumes,
            workId,
        )?.let { NextVolume(it.workId, it.itemId!!, it.title, it.volumeNumber, it.chapterNumber) }

    /** From the downloaded copy: the pages are files, the work (title, series, direction) comes from the manifest. */
    private suspend fun openLocal(
        manifest: DownloadManifest,
        dir: File,
        spot: Int?,
    ): ComicReady {
        val work = manifest.work
        _mayHide.value = work?.canIdentify == true
        // All from this device: the server is only asked afterwards (see [refreshLocal]).
        val progress = begin()
        if (spot != null) _returnPage.value = startPage(progress).takeIf { progress != null }
        val seriesDetail = work?.series?.let { series.cachedDetail(it.id) }
        val workId = manifest.workId
        val key = ComicSettingsStore.key(work?.series?.id, workId)
        settingsKey = key
        val settings = settingsStore.load(key) ?: settingsStore.start(work?.readingDirection ?: seriesDetail?.readingDirection)
        pageCount = manifest.pages.size
        seriesToAsk = work?.series?.let { it.id to workId }
        opened = StoredPlace(progress)
        return ComicReady(
            title = work?.title ?: manifest.item?.workTitle.orEmpty(),
            source = LocalPageSource(dir, manifest.pages),
            settings = settings,
            startPage = spot ?: startPage(progress, since),
            next = seriesDetail?.let { nextOf(it, workId) },
        )
    }

    /** What the server knows and the device does not yet: a newer place. */
    private fun refreshLocal(start: ProgressInfoDto?) {
        watching?.cancel()
        watching =
            viewModelScope.launch {
                val store = progress ?: return@launch
                val theirs = store.movedElsewhere(itemId, start)?.takeIf { it.updatedAt > since } ?: return@launch
                val page = startPage(theirs)
                if (page == shownPage) return@launch
                // Visiting a clipping: the page to go back to is theirs, unless reading here still waits to be sent.
                if (visiting != null && !store.unsent(itemId)) {
                    store.answer(theirs, jump = true)
                    _returnPage.value = page
                } else {
                    offer(theirs)
                }
            }
    }

    private suspend fun offer(theirs: ProgressInfoDto) {
        offered = theirs
        if (dismissed) return
        val name =
            runCatching { api.devices().firstOrNull { it.id == theirs.deviceId }?.name }
                .onFailure { if (it is CancellationException) throw it }
                .getOrNull()
        // Answered or waved away while the name was on its way.
        if (dismissed || offered !== theirs) return
        _newer.value = NewerPage(startPage(theirs), theirs.percent, name, theirs.updatedAt)
    }

    /** Waved away, not answered: pages stay on the phone and the next opening asks again. */
    fun dismissNewer() {
        dismissed = true
        _newer.value = null
    }

    /** The volume that follows, as the server says now. */
    private suspend fun refreshNext(
        seriesId: Long,
        workId: Long,
    ) {
        val detail =
            runCatching { series.detail(seriesId) }.onFailure { if (it is CancellationException) throw it }.getOrNull() ?: return
        _state.update { if (it is ComicLoadState.Ready) ComicLoadState.Ready(it.comic.copy(next = nextOf(detail, workId))) else it }
    }

    /** The answer to "jump to the newer page?". */
    fun answerNewer(accept: Boolean) {
        val theirs = offered ?: return
        val offer = _newer.value ?: return
        offered = null
        _newer.value = null
        if (accept) {
            val ready = _state.value as? ComicLoadState.Ready ?: return
            openedPage = offer.page
            shownPage = offer.page
            moved = false
            // Their page can be beyond what was counted here before.
            (ready.comic.source as? ApiPageSource)?.reach(offer.page)
            _state.value = ComicLoadState.Ready(ready.comic.copy(startPage = offer.page, jumps = ready.comic.jumps + 1))
            saveScope.launch { progress?.answer(theirs, jump = true) }
        } else {
            val page = shownPage.takeIf { moved && shownPages > 0 }
            val pages = shownPages
            saveScope.launch {
                progress?.answer(theirs, jump = false)
                // Keep reading here, dated after theirs.
                if (page != null) {
                    saver.offer(ProgressBodies.comic(page, pages, maxOf(clock() / 1000, theirs.updatedAt), fractionOf(page, pages)))
                }
            }
        }
    }

    fun onSettingsChanged(settings: ComicSettings) {
        val ready = (_state.value as? ComicLoadState.Ready) ?: return
        _state.value = ComicLoadState.Ready(ready.comic.copy(settings = settings))
        val key = settingsKey ?: return
        saveScope.launch { settingsStore.save(key, settings) }
    }

    /** "Use for all comics". */
    fun useForAll(settings: ComicSettings) {
        saveScope.launch { settingsStore.saveDefault(settings) }
    }

    /** The reader moved to [page] (1-based). Saved now: the page reporter in the UI already debounced it. */
    fun onPage(
        page: Int,
        pages: Int,
    ) {
        // Opening, a rotation or a change of layout report nothing but the visited page; another page is a turn.
        visiting?.let {
            if (page == it) return
            endVisit()
            moved = true
        }
        shownPage = page
        shownPages = pages
        pageCount = pages
        nearTheEnd(page)
        if (_looking.value) return
        if (!moved && page == openedPage) return
        moved = true
        saver.offer(ProgressBodies.comic(page, pages, clock() / 1000, fractionOf(page, pages)))
    }

    /** The reader paused or closed: the server is told the last page now (ADR 0032). */
    fun leave() {
        saveScope.launch { saver.flush() }
    }

    companion object {
        private const val RETRY_MS = 15_000L

        /** Pages left at which the next volume is made ready. */
        private const val END_PAGES = 3

        /** How long what can wait does wait for the first page. */
        private const val PAGE_FIRST_MS = 3_000L

        /**
         * The page to open at: the saved one, or the first when there is none, the comic was finished, or the place is from
         * before [since].
         */
        fun startPage(
            saved: ProgressInfoDto?,
            since: Long = 0,
        ): Int {
            if (saved == null || saved.percent >= 100.0 || (since > 0 && saved.updatedAt <= since)) return 1
            val page = runCatching { saved.locator["page"]?.jsonPrimitive?.int }.getOrNull() ?: return 1
            return page.coerceAtLeast(1)
        }
    }
}
