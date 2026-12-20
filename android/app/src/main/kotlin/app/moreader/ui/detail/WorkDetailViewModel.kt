package app.moreader.ui.detail

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.moreader.data.model.WorkDetail
import app.moreader.data.repo.BookRepository
import app.moreader.data.repo.LibraryRepository
import app.moreader.data.repo.LoadError
import app.moreader.data.repo.toBookFormat
import app.moreader.data.repo.toLoadError
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

data class WorkDetailState(
    /** From the cache: what was loaded before shows at once, the refresh then updates it. */
    val work: WorkDetail? = null,
    val refreshing: Boolean = true,
    val error: LoadError? = null,
    /** Percent read (0 to 100) per item id, for the books the server has a position for. */
    val progress: Map<Long, Double> = emptyMap(),
)

class WorkDetailViewModel(
    private val repository: LibraryRepository,
    private val workId: Long,
    /** Null: no reading, so no progress to show. */
    private val books: BookRepository? = null,
) : ViewModel() {
    private val refresh = MutableStateFlow(Pair(true, null as LoadError?))
    private val progress = MutableStateFlow<Map<Long, Double>>(emptyMap())

    val state: StateFlow<WorkDetailState> =
        combine(repository.observeWork(workId), refresh, progress) { work, (busy, error), read ->
            WorkDetailState(work, busy, error, read)
        }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), WorkDetailState())

    init {
        refresh()
    }

    /** Where the user is in each book of this work, best effort: no progress shown is no problem. */
    private suspend fun loadProgress() {
        val repo = books ?: return
        val items = repository
            .observeWork(workId)
            .first()
            ?.items
            .orEmpty()
            .filter { it.kind.toBookFormat() != null && !it.missing }
        for (item in items) {
            try {
                repo.percent(item.id)?.let { percent -> progress.update { it + (item.id to percent) } }
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                // offline or an old server: the button just says "Read"
            }
        }
    }

    fun refresh() {
        refresh.update { true to null }
        viewModelScope.launch {
            val error =
                try {
                    repository.refreshWork(workId)
                    null
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    e.toLoadError()
                }
            refresh.value = false to error
            loadProgress()
        }
    }
}
