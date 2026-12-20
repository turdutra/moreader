package app.moreader.ui.detail

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.moreader.data.model.WorkDetail
import app.moreader.data.repo.LibraryRepository
import app.moreader.data.repo.LoadError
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
)

class WorkDetailViewModel(
    private val repository: LibraryRepository,
    private val workId: Long,
) : ViewModel() {
    private val refresh = MutableStateFlow(Pair(true, null as LoadError?))

    val state: StateFlow<WorkDetailState> =
        combine(repository.observeWork(workId), refresh) { work, (busy, error) ->
            WorkDetailState(work, busy, error)
        }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), WorkDetailState())

    init {
        refresh()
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
        }
    }
}
