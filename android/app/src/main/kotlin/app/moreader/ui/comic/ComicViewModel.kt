package app.moreader.ui.comic

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.moreader.audio.ProgressBodies
import app.moreader.audio.ProgressSaver
import app.moreader.comic.ApiPageSource
import app.moreader.comic.ComicSettingsStore
import app.moreader.comic.LocalPageSource
import app.moreader.data.api.MoreaderApi
import app.moreader.data.api.ProgressInfoDto
import app.moreader.data.download.DownloadManifest
import app.moreader.data.download.LocalDownloads
import app.moreader.data.model.SeriesDetail
import app.moreader.data.repo.LoadError
import app.moreader.data.repo.SeriesOrder
import app.moreader.data.repo.SeriesRepository
import app.moreader.data.repo.toLoadError
import app.moreader.data.sync.Bookmark
import app.moreader.data.sync.BookmarkRepository
import app.moreader.data.sync.ProgressStore
import app.moreader.feature.comic.ComicSettings
import app.moreader.feature.comic.PageSource
import app.moreader.marks.mark
import app.moreader.marks.timed
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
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
 * series' remembered reader settings and the volume that follows. Progress goes to the server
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
    /** Page bookmarks, offline first; null: the reader has none. */
    private val bookmarkStore: BookmarkRepository? = null,
    /**
     * Opened at a clipping: its page (1-based). A visit: the saved place is not overwritten by it, until the user
     * turns to another page.
     */
    private val visit: (suspend () -> Int?)? = null,
) : ViewModel() {
    /** The page of the clipping while visiting, else null. */
    private var visiting: Int? = null

    private val _returnPage = MutableStateFlow<Int?>(null)

    /** While visiting: the page (1-based) the user is really on. */
    val returnPage: StateFlow<Int?> = _returnPage

    /** "Back to where I was", or the user turned a page: what is shown from now is where they are. */
    fun endVisit() {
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
        mark { "comic.load item=$itemId" }
        viewModelScope.launch {
            try {
                val comic = open()
                mark { "comic.ready item=$itemId page=${comic.startPage} local=${opened != null}" }
                openedPage = comic.startPage
                shownPage = comic.startPage
                moved = false
                _state.value = ComicLoadState.Ready(comic)
                opened?.let { refreshLocal(it.row) }
                seriesToAsk?.let { (seriesId, workId) -> viewModelScope.launch { refreshNext(seriesId, workId) } }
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

    private suspend fun savedPosition(): ProgressInfoDto? =
        runCatching { if (progress == null) api.progress(itemId) else progress.get(itemId) }
            .onFailure { if (it is CancellationException) throw it }
            .getOrNull()

    private suspend fun open(): ComicReady {
        val spot = visit?.invoke()
        visiting = spot
        val dir = downloads?.directory(itemId)
        val manifest = if (dir != null) downloads?.manifest(itemId)?.takeIf { it.kind == "comic" && it.pages.isNotEmpty() } else null
        if (manifest != null && dir != null) return openLocal(manifest, dir, spot)
        return openRemote(spot)
    }

    /** What needs no other answer first is asked for together: every wait in a row is one more before the first page. */
    private suspend fun openRemote(spot: Int?): ComicReady =
        coroutineScope {
            val source = ApiPageSource(api, itemId)
            viewModelScope.launch {
                try {
                    source.pages()
                } catch (e: CancellationException) {
                    throw e
                } catch (_: Exception) {
                    // The reader asks again, and says so when it fails.
                }
            }
            val saved =
                async {
                    timed({ "comic.position" }) { savedPosition() }.also { timed({ "comic.begin" }) { progress?.startReading(itemId) } }
                }
            val work = timed({ "comic.work" }) { api.work(api.item(itemId).workId) }
            val row = saved.await()
            if (spot != null) _returnPage.value = startPage(row).takeIf { row != null }
            // As stored from an earlier visit; what the server says now follows once the comic is open.
            val stored = work.series?.let { series.cachedDetail(it.id) }
            seriesToAsk = stored?.let { it.id to work.id }
            val seriesDetail =
                stored ?: work.series?.let {
                    runCatching { timed({ "comic.series" }) { series.detail(it.id) } }
                        .onFailure { e ->
                            if (e is CancellationException) throw e
                        }.getOrNull()
                }
            val key = ComicSettingsStore.key(work.series?.id, work.id)
            settingsKey = key
            val settings =
                timed({ "comic.settings" }) { settingsStore.load(key) }
                    ?: ComicSettingsStore.initial(work.readingDirection ?: seriesDetail?.readingDirection)
            ComicReady(
                title = work.title,
                source = source,
                settings = settings,
                startPage = spot ?: startPage(row),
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
        // All from this device: the server is only asked afterwards (see [refreshLocal]).
        val progress = progress?.startReading(itemId)
        if (spot != null) _returnPage.value = startPage(progress).takeIf { progress != null }
        val seriesDetail = work?.series?.let { series.cachedDetail(it.id) }
        val workId = manifest.workId
        val key = ComicSettingsStore.key(work?.series?.id, workId)
        settingsKey = key
        val settings = settingsStore.load(key) ?: ComicSettingsStore.initial(work?.readingDirection ?: seriesDetail?.readingDirection)
        seriesToAsk = work?.series?.let { it.id to workId }
        opened = StoredPlace(progress)
        return ComicReady(
            title = work?.title ?: manifest.item?.workTitle.orEmpty(),
            source = LocalPageSource(dir, manifest.pages),
            settings = settings,
            startPage = spot ?: startPage(progress),
            next = seriesDetail?.let { nextOf(it, workId) },
        )
    }

    /** What the server knows and the device does not yet: a newer place. */
    private fun refreshLocal(start: ProgressInfoDto?) {
        watching?.cancel()
        watching =
            viewModelScope.launch {
                val store = progress ?: return@launch
                val theirs = store.movedElsewhere(itemId, start) ?: return@launch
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
            _state.value = ComicLoadState.Ready(ready.comic.copy(startPage = offer.page, jumps = ready.comic.jumps + 1))
            saveScope.launch { progress?.answer(theirs, jump = true) }
        } else {
            val page = shownPage.takeIf { moved && shownPages > 0 }
            val pages = shownPages
            saveScope.launch {
                progress?.answer(theirs, jump = false)
                // Keep reading here, dated after theirs.
                if (page != null) saver.offer(ProgressBodies.comic(page, pages, maxOf(clock() / 1000, theirs.updatedAt)))
            }
        }
    }

    fun onSettingsChanged(settings: ComicSettings) {
        val ready = (_state.value as? ComicLoadState.Ready) ?: return
        _state.value = ComicLoadState.Ready(ready.comic.copy(settings = settings))
        val key = settingsKey ?: return
        saveScope.launch { settingsStore.save(key, settings) }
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
        if (!moved && page == openedPage) return
        moved = true
        saver.offer(ProgressBodies.comic(page, pages, clock() / 1000))
    }

    /** The reader paused or closed: the server is told the last page now (ADR 0032). */
    fun leave() {
        saveScope.launch { saver.flush() }
    }

    companion object {
        private const val RETRY_MS = 15_000L

        /** The page to open at: the saved one, or the first when there is none or the comic was finished. */
        fun startPage(saved: ProgressInfoDto?): Int {
            if (saved == null || saved.percent >= 100.0) return 1
            val page = runCatching { saved.locator["page"]?.jsonPrimitive?.int }.getOrNull() ?: return 1
            return page.coerceAtLeast(1)
        }
    }
}
