package app.moreader.ui.trash

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.moreader.data.api.TrashEntryDto
import app.moreader.data.repo.LibraryRepository
import app.moreader.data.repo.LoadError
import app.moreader.data.repo.toLoadError
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** What the screen says once, after an action. */
sealed interface TrashNotice {
    data class Restored(
        val title: String,
    ) : TrashNotice

    /** "Empty trash" left some entries. */
    data class Kept(
        val count: Int,
    ) : TrashNotice
}

data class TrashState(
    val entries: List<TrashEntryDto> = emptyList(),
    val loading: Boolean = true,
    /** The list was read at least once. */
    val loaded: Boolean = false,
    /** The server has no trash: it is older than ADR 0030. */
    val unsupported: Boolean = false,
    val error: LoadError? = null,
    /** An action is on its way: no other one starts. */
    val busy: Boolean = false,
    val actionError: LoadError? = null,
    val notice: TrashNotice? = null,
)

/** The trash (ADR 0030), for admins: online only. [onRestored] makes the lists show the book again. */
class TrashViewModel(
    private val repository: LibraryRepository,
    private val onRestored: () -> Unit = {},
) : ViewModel() {
    private val _state = MutableStateFlow(TrashState())
    val state: StateFlow<TrashState> = _state

    /** Asked by the screen each time it opens. */
    fun refresh() {
        _state.update { it.copy(loading = true, error = null) }
        viewModelScope.launch { load() }
    }

    /** "Retry": try the server at once. */
    fun retry() {
        repository.reachability?.retryNow()
        refresh()
    }

    private suspend fun load() {
        try {
            val list = repository.trash()
            _state.update { it.copy(entries = list.entries, loading = false, loaded = true, unsupported = false, error = null) }
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            val error = e.toLoadError()
            val old = error is LoadError.Server && error.status == 404
            _state.update { it.copy(loading = false, unsupported = old, error = error.takeUnless { old }) }
        }
    }

    fun restore(entry: TrashEntryDto) =
        act {
            repository.restore(entry.id)
            onRestored()
            TrashNotice.Restored(entry.title)
        }

    fun deleteForever(entry: TrashEntryDto) =
        act {
            repository.deleteForever(entry.id)
            null
        }

    fun emptyTrash() =
        act {
            val result = repository.emptyTrash()
            if (result.kept > 0) TrashNotice.Kept(result.kept.toInt()) else null
        }

    /** Runs one action, then reads the list again, also after a failure: it may have changed meanwhile. */
    private fun act(action: suspend () -> TrashNotice?) {
        if (_state.value.busy) return
        _state.update { it.copy(busy = true, actionError = null, notice = null) }
        viewModelScope.launch {
            try {
                val notice = action()
                _state.update { it.copy(notice = notice) }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                _state.update { it.copy(actionError = e.toLoadError()) }
            }
            load()
            _state.update { it.copy(busy = false) }
        }
    }

    fun noticeShown() = _state.update { it.copy(notice = null) }
}
