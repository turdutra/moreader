package app.moreader.ui.detail

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.moreader.data.model.ItemKind
import app.moreader.data.model.ItemProgress
import app.moreader.data.model.WorkDetail
import app.moreader.data.model.WorkItem
import app.moreader.data.repo.LibraryRepository
import app.moreader.data.repo.LoadError
import app.moreader.data.repo.toBookFormat
import app.moreader.data.repo.toLoadError
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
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
)

class WorkDetailViewModel(
    private val repository: LibraryRepository,
    private val workId: Long,
) : ViewModel() {
    private val refresh = MutableStateFlow(Pair(true, null as LoadError?))

    private val progress = MutableStateFlow<Map<Long, ItemProgress>>(emptyMap())

    val state: StateFlow<WorkDetailState> =
        combine(repository.observeWork(workId), refresh, progress) { work, (busy, error), progress ->
            WorkDetailState(work, busy, error, progress)
        }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), WorkDetailState())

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
