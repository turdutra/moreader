package app.moreader.ui.journal

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.moreader.data.api.ApiException
import app.moreader.data.api.MoreaderApi
import app.moreader.data.journal.ImportBusy
import app.moreader.data.journal.ImportError
import app.moreader.data.journal.ImportOptions
import app.moreader.data.journal.ImportUi
import app.moreader.data.journal.MAX_IMPORT_BYTES
import app.moreader.data.journal.toImportError
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** "Import…" of the Journal (ADR 0039): the server does the work, so it needs a connection. */
class ImportViewModel(
    private val api: MoreaderApi,
    /** The Journal is to be read again: something was imported or taken back. */
    private val onChanged: () -> Unit,
) : ViewModel() {
    private val _state = MutableStateFlow(ImportUi())
    val state: StateFlow<ImportUi> = _state

    /** The chosen file, kept while the dialog is open so that a tick can read it again. */
    private var file: ByteArray? = null
    private var reading: Job? = null

    /** The dialog opens: forget the last one, and ask for the earlier imports. */
    fun open() {
        if (_state.value.busy == ImportBusy.Importing) return
        reading?.cancel()
        file = null
        _state.value = ImportUi()
        viewModelScope.launch { loadEarlier() }
    }

    /** The dialog is gone, and the file with it: up to 10 MB, and the Journal stays for as long as the app runs. */
    fun close() {
        reading?.cancel()
        file = null
    }

    /** [load] gives the bytes of the file, at most one more than the limit, or null when it cannot be opened. */
    fun choose(load: suspend () -> ByteArray?) {
        reading?.cancel()
        file = null
        _state.update { it.copy(preview = null, result = null, error = null) }
        reading =
            viewModelScope.launch {
                _state.update { it.copy(busy = ImportBusy.Reading) }
                val bytes = load()
                when {
                    bytes == null -> {
                        fail(ImportError.CannotRead)
                    }

                    bytes.size > MAX_IMPORT_BYTES -> {
                        fail(ImportError.TooBig)
                    }

                    else -> {
                        file = bytes
                        preview()
                    }
                }
            }
    }

    fun options(options: ImportOptions) {
        _state.update { it.copy(options = options) }
        if (file == null) return
        reading?.cancel()
        reading = viewModelScope.launch { preview() }
    }

    fun start() {
        val bytes = file ?: return
        if (_state.value.busy != null) return
        _state.update { it.copy(busy = ImportBusy.Importing, error = null) }
        viewModelScope.launch {
            attempt {
                val result = api.createImport(bytes, _state.value.options.query())
                _state.update { it.copy(result = result, busy = null) }
                onChanged()
                loadEarlier()
            }
        }
    }

    fun undo(id: Long) {
        if (_state.value.busy != null) return
        _state.update { it.copy(busy = ImportBusy.Undoing, error = null) }
        viewModelScope.launch {
            attempt {
                api.undoImport(id)
                _state.update { it.copy(busy = null, undone = it.undone || it.result?.id == id) }
                onChanged()
                loadEarlier()
            }
        }
    }

    private suspend fun preview() {
        val bytes = file ?: return
        _state.update { it.copy(busy = ImportBusy.Reading, error = null) }
        attempt {
            val preview = api.previewImport(bytes, _state.value.options.query())
            _state.update { it.copy(preview = preview, busy = null) }
        }
    }

    private suspend fun loadEarlier() {
        attempt {
            try {
                val earlier = api.imports()
                _state.update { it.copy(earlier = earlier) }
            } catch (e: ApiException) {
                // A server from before imports has no such route.
                if (e.status != 404) throw e
                fail(ImportError.NotSupported)
            }
        }
    }

    private suspend fun attempt(block: suspend () -> Unit) {
        try {
            block()
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            fail(e.toImportError())
        }
    }

    private fun fail(error: ImportError) = _state.update { it.copy(busy = null, error = error) }
}
