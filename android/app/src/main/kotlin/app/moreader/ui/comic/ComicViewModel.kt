package app.moreader.ui.comic

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.moreader.audio.ProgressBodies
import app.moreader.audio.ProgressSaver
import app.moreader.comic.ApiPageSource
import app.moreader.comic.ComicSettingsStore
import app.moreader.data.api.MoreaderApi
import app.moreader.data.api.ProgressInfoDto
import app.moreader.data.repo.LoadError
import app.moreader.data.repo.SeriesOrder
import app.moreader.data.repo.SeriesRepository
import app.moreader.data.repo.toLoadError
import app.moreader.feature.comic.ComicSettings
import app.moreader.feature.comic.PageSource
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonPrimitive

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
) : ViewModel() {
    private val _state = MutableStateFlow<ComicLoadState>(ComicLoadState.Loading)
    val state: StateFlow<ComicLoadState> = _state

    private val saver =
        ProgressSaver(
            scope = saveScope,
            sink = { body -> api.putProgress(itemId, body) },
            // The reader already debounces (2 s): every report goes out at once.
            intervalMs = 0,
            retryMs = RETRY_MS,
            clock = clock,
        )
    private var settingsKey: String? = null

    init {
        load()
    }

    fun load() {
        _state.value = ComicLoadState.Loading
        viewModelScope.launch {
            try {
                _state.value = ComicLoadState.Ready(open())
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                _state.value = ComicLoadState.Failed(e.toLoadError())
            }
        }
    }

    private suspend fun open(): ComicReady {
        val item = api.item(itemId)
        val work = api.work(item.workId)
        val progress = runCatching { api.progress(itemId) }.onFailure { if (it is CancellationException) throw it }.getOrNull()
        val seriesDetail = work.series?.let {
            runCatching { series.detail(it.id) }
                .onFailure { e ->
                    if (e is CancellationException) throw e
                }.getOrNull()
        }
        val key = ComicSettingsStore.key(work.series?.id, work.id)
        settingsKey = key
        val settings = settingsStore.load(key) ?: ComicSettingsStore.initial(work.readingDirection ?: seriesDetail?.readingDirection)
        val next = seriesDetail?.let { SeriesOrder.nextAfter(it.volumes, work.id) }
        return ComicReady(
            title = work.title,
            source = ApiPageSource(api, itemId),
            settings = settings,
            startPage = startPage(progress),
            next = next?.let { NextVolume(it.workId, it.itemId!!, it.title, it.volumeNumber, it.chapterNumber) },
        )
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
        saver.offer(ProgressBodies.comic(page, pages, clock() / 1000))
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
