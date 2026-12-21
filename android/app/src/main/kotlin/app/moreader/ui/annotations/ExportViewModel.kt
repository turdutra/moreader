package app.moreader.ui.annotations

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.moreader.data.export.AnnotationExporter
import app.moreader.data.repo.LoadError
import app.moreader.data.repo.toLoadError
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import java.io.File

sealed interface ExportState {
    data object Idle : ExportState

    data object Working : ExportState

    /** The Markdown file is on the device: share it or save it. */
    data class Ready(
        val file: File,
    ) : ExportState

    data class Failed(
        val error: LoadError,
    ) : ExportState
}

/** Fetches the Markdown export of a book for the dialog that shares or saves it. */
class ExportViewModel(
    private val exporter: AnnotationExporter?,
) : ViewModel() {
    private val _state = MutableStateFlow<ExportState>(ExportState.Idle)
    val state: StateFlow<ExportState> = _state.asStateFlow()

    fun export(itemId: Long) {
        val source = exporter ?: return
        if (_state.value == ExportState.Working) return
        _state.value = ExportState.Working
        viewModelScope.launch {
            _state.value =
                try {
                    ExportState.Ready(source.export(itemId))
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    ExportState.Failed(e.toLoadError())
                }
        }
    }

    fun dismiss() {
        _state.value = ExportState.Idle
    }
}
