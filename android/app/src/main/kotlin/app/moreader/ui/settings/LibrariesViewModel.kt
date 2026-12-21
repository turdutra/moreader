package app.moreader.ui.settings

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.moreader.data.repo.LoadError
import app.moreader.data.repo.toLoadError
import app.moreader.data.sync.LibraryVisibilityRepository
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch

class LibrariesViewModel(
    private val repository: LibraryVisibilityRepository,
    /** Whether a choice made here still waits for the server. */
    private val waiting: suspend () -> Boolean = { false },
    private val onUnauthorized: () -> Unit = {},
) : ViewModel() {
    private val refresh = MutableStateFlow(true to null as LoadError?)

    val state: StateFlow<LibrariesState> =
        combine(repository.observeLibraries(), refresh) { libraries, (loading, error) -> LibrariesState(libraries, loading, error) }
            .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), LibrariesState())

    init {
        viewModelScope.launch {
            val error =
                try {
                    repository.refresh(waiting)
                    null
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    val error = e.toLoadError()
                    if (error == LoadError.SessionExpired) onUnauthorized()
                    error
                }
            refresh.value = false to error
        }
    }

    fun toggle(
        id: Long,
        shown: Boolean,
    ) {
        viewModelScope.launch { repository.setShown(id, shown) }
    }
}
