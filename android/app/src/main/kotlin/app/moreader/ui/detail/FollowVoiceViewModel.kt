package app.moreader.ui.detail

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.moreader.data.api.AlignmentDto
import app.moreader.data.api.ApiException
import app.moreader.data.api.BadResponseException
import app.moreader.data.api.MoreaderApi
import app.moreader.data.api.VoiceModelDto
import app.moreader.data.repo.LoadError
import app.moreader.data.repo.toLoadError
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import java.io.IOException

data class FollowVoiceState(
    val open: Boolean = false,
    /** Null until the server said, and with a server that has no such thing. */
    val alignment: AlignmentDto? = null,
    /** The model of the book's language, while it is not installed. */
    val model: VoiceModelDto? = null,
    /** An action is on its way: its button is off. */
    val busy: Boolean = false,
    val error: LoadError? = null,
) {
    /** The gear has the entry only when something can be done for this book. */
    val possible: Boolean get() = alignment?.possible == true

    /** Something runs on the server: the dialog asks again every few seconds. */
    val running: Boolean get() = alignment?.state == "queued" || alignment?.state == "running" || model?.installing == true
}

/** The admin's "Follow the voice…" of one book (ADR 0040, level 2). */
class FollowVoiceViewModel(
    private val api: MoreaderApi,
    private val workId: Long,
) : ViewModel() {
    private val _state = MutableStateFlow(FollowVoiceState())
    val state: StateFlow<FollowVoiceState> = _state.asStateFlow()

    fun open() {
        _state.update { it.copy(open = true, error = null) }
        refresh()
    }

    fun close() = _state.update { it.copy(open = false) }

    fun refresh() {
        viewModelScope.launch { quietly { load() } }
    }

    fun install() {
        val language = _state.value.alignment?.language ?: return
        act { api.installVoiceModel(language) }
    }

    fun cancelInstall() {
        val language = _state.value.alignment?.language ?: return
        act { api.removeVoiceModel(language) }
    }

    fun start() = act { api.startAlignment(workId) }

    fun accept() = act { api.acceptAlignment(workId) }

    /** Stops what runs, or removes what is there. */
    fun remove() = act { api.removeAlignment(workId) }

    private fun act(action: suspend () -> Unit) {
        if (_state.value.busy) return
        _state.update { it.copy(busy = true, error = null) }
        viewModelScope.launch {
            quietly {
                try {
                    action()
                } finally {
                    // Also after a refusal: what it was refused for is what there is to see.
                    load()
                }
            }
            _state.update { it.copy(busy = false) }
        }
    }

    private suspend fun load() {
        val alignment = api.alignment(workId)
        val model =
            alignment?.language?.takeIf { alignment.possible && !alignment.modelInstalled }?.let { language ->
                api.voiceModels().firstOrNull { it.language == language }
            }
        _state.update { it.copy(alignment = alignment, model = model) }
    }

    private suspend fun quietly(work: suspend () -> Unit) {
        try {
            work()
        } catch (e: IOException) {
            failed(e)
        } catch (e: ApiException) {
            failed(e)
        } catch (e: BadResponseException) {
            failed(e)
        }
    }

    private fun failed(error: Exception) = _state.update { it.copy(error = error.toLoadError()) }
}
