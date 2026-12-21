package app.moreader.ui.downloads

import app.moreader.data.download.DownloadManager
import app.moreader.data.download.DownloadPlan
import app.moreader.data.download.EnqueueResult
import app.moreader.data.repo.LoadError
import app.moreader.data.repo.toLoadError
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch

/** What the download dialogs show. */
sealed interface DownloadPrompt {
    /** Asking the server what the files weigh. */
    data object Planning : DownloadPrompt

    /** "Download 12 items (1.3 GB)?" */
    data class Confirm(
        val plan: DownloadPlan,
    ) : DownloadPrompt

    data class Done(
        val result: EnqueueResult,
        val alreadyThere: Int,
    ) : DownloadPrompt

    data class Failed(
        val error: LoadError,
    ) : DownloadPrompt
}

/**
 * The "Download" flow shared by the screens (a book, a series, a folder): plan, confirm when it is more than one item
 * or more than [confirmAboveBytes], queue, and tell what happened (queued, over the storage limit, no room).
 */
class DownloadRequester(
    private val downloads: DownloadManager,
    private val scope: CoroutineScope,
    private val confirmAboveBytes: Long = 25L * 1000 * 1000,
) {
    private val _prompt = MutableStateFlow<DownloadPrompt?>(null)
    val prompt: StateFlow<DownloadPrompt?> = _prompt

    /** Downloads the readable items (or the audiobook) of [workIds], or just [onlyItem]. */
    fun request(
        workIds: List<Long>,
        onlyItem: Long? = null,
    ) {
        _prompt.value = DownloadPrompt.Planning
        scope.launch {
            try {
                val plan = downloads.plan(workIds, onlyItem)
                if (plan.items.size > 1 || plan.totalBytes >= confirmAboveBytes) {
                    _prompt.value = DownloadPrompt.Confirm(plan)
                } else {
                    _prompt.value = DownloadPrompt.Done(downloads.enqueue(plan), plan.alreadyThere)
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                _prompt.value = DownloadPrompt.Failed(e.toLoadError())
            }
        }
    }

    fun confirm() {
        val plan = (_prompt.value as? DownloadPrompt.Confirm)?.plan ?: return
        _prompt.value = DownloadPrompt.Planning
        scope.launch { _prompt.value = DownloadPrompt.Done(downloads.enqueue(plan), plan.alreadyThere) }
    }

    fun dismiss() {
        _prompt.value = null
    }
}
