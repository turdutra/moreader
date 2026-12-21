package app.moreader.ui.downloads

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.moreader.data.db.DownloadEntity
import app.moreader.data.download.DownloadManager
import app.moreader.data.download.DownloadSettings
import app.moreader.data.download.DownloadSettingsStore
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch

data class DownloadsState(
    val items: List<DownloadEntity> = emptyList(),
    val settings: DownloadSettings = DownloadSettings(),
    /** Bytes the downloads hold on this device. */
    val usedBytes: Long = 0,
    /** A check for changed files is running. */
    val checking: Boolean = false,
    /** The result of the last check: how many downloads were fetched again, or null. */
    val checkedChanged: Int? = null,
)

/** The Downloads screen: what is on the device, its settings, delete one or all. */
class DownloadsViewModel(
    private val downloads: DownloadManager,
    private val settingsStore: DownloadSettingsStore,
) : ViewModel() {
    private val busy = MutableStateFlow(Pair(false, null as Int?))

    val state: StateFlow<DownloadsState> =
        combine(downloads.observeAll(), settingsStore.flow, busy) { items, settings, (checking, changed) ->
            DownloadsState(items, settings, items.sumOf { it.bytes }, checking, changed)
        }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), DownloadsState())

    fun setWifiOnly(value: Boolean) {
        viewModelScope.launch {
            settingsStore.setWifiOnly(value)
            downloads.rescheduleWaiting()
        }
    }

    fun setLimitGb(gb: Int) {
        viewModelScope.launch { settingsStore.setLimitBytes(gb * 1_000_000_000L) }
    }

    fun setComicWidth(width: Int) {
        viewModelScope.launch { settingsStore.setComicWidth(width) }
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
