package app.moreader.ui.downloads

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.moreader.data.db.DownloadEntity
import app.moreader.data.download.AfterFinish
import app.moreader.data.download.DownloadManager
import app.moreader.data.download.DownloadSettings
import app.moreader.data.download.DownloadSettingsStore
import app.moreader.data.download.DownloadSort
import app.moreader.data.download.DownloadState
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

data class DownloadsState(
    val items: List<DownloadEntity> = emptyList(),
    val settings: DownloadSettings = DownloadSettings(),
    /** Bytes the downloads hold on this device. */
    val usedBytes: Long = 0,
    /** A check for changed files is running. */
    val checking: Boolean = false,
    /** The result of the last check: how many downloads were fetched again, or null. */
    val checkedChanged: Int? = null,
    /** Room left on the device. */
    val freeBytes: Long = 0,
    /** Works the user has finished reading or listening to. */
    val finishedWorks: Set<Long> = emptySet(),
) {
    /** What "Remove finished books" takes. */
    val finished: List<DownloadEntity>
        get() = items.filter { it.workId in finishedWorks && it.state == DownloadState.COMPLETE }
}

/**
 * The order of the Downloads screen: what is on its way first, in the order it is fetched, then what failed, then what
 * is on the device in the order the user chose. A download never opened counts from when it arrived.
 */
fun orderDownloads(
    items: List<DownloadEntity>,
    sort: DownloadSort,
): List<DownloadEntity> {
    val (complete, unfinished) = items.partition { it.state == DownloadState.COMPLETE }
    val queue =
        unfinished.sortedWith(
            compareBy<DownloadEntity>({ it.state == DownloadState.FAILED }, { it.createdAt }, { it.queuePos }, { it.itemId }),
        )
    val done =
        when (sort) {
            DownloadSort.LastOpened -> complete.sortedByDescending { maxOf(it.openedAt, it.completedAt) }
            DownloadSort.Size -> complete.sortedByDescending { it.bytes }
            DownloadSort.Title -> complete.sortedWith(compareBy(String.CASE_INSENSITIVE_ORDER) { it.title })
        }
    return queue + done
}

/** The Downloads screen: what is on the device, its settings, delete one or all. */
class DownloadsViewModel(
    private val downloads: DownloadManager,
    private val settingsStore: DownloadSettingsStore,
) : ViewModel() {
    private val busy = MutableStateFlow(Pair(false, null as Int?))

    val state: StateFlow<DownloadsState> =
        combine(
            downloads.observeAll(),
            settingsStore.flow,
            busy,
            downloads.observeFinishedWorkIds(),
        ) { items, settings, (checking, changed), finished ->
            DownloadsState(
                orderDownloads(items, settings.sort),
                settings,
                items.sumOf { it.bytes },
                checking,
                changed,
                downloads.freeBytes(),
                finished,
            )
        }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), DownloadsState())

    fun setWifiOnly(value: Boolean) {
        viewModelScope.launch {
            // Leaving the screen between the two would keep the old jobs under the new rule.
            withContext(NonCancellable) {
                settingsStore.setWifiOnly(value)
                downloads.rescheduleWaiting()
            }
        }
    }

    fun setLimitGb(gb: Int) {
        viewModelScope.launch { settingsStore.setLimitBytes(gb * 1_000_000_000L) }
    }

    fun setComicWidth(width: Int) {
        viewModelScope.launch { settingsStore.setComicWidth(width) }
    }

    fun setSort(sort: DownloadSort) {
        viewModelScope.launch { settingsStore.setSort(sort) }
    }

    fun setAfterFinish(choice: AfterFinish) {
        viewModelScope.launch { settingsStore.setAfterFinish(choice) }
    }

    fun removeFinished() {
        viewModelScope.launch { downloads.removeFinished() }
    }

    fun delete(itemId: Long) {
        viewModelScope.launch { downloads.delete(itemId) }
    }

    fun deleteAll() {
        viewModelScope.launch { downloads.deleteAll() }
    }

    fun retry(itemId: Long) {
        viewModelScope.launch { downloads.retry(itemId) }
    }

    /** Asks the server whether the downloaded files changed or are no longer allowed. */
    fun check() {
        busy.value = true to null
        viewModelScope.launch {
            try {
                val removed = downloads.verifyAccess().size
                val changed = downloads.checkForUpdates().size
                busy.value = false to (removed + changed)
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                busy.value = false to null
            }
        }
    }
}
