package app.moreader.ui.downloads

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.moreader.data.db.DownloadEntity
import app.moreader.data.db.PhoneBookEntity
import app.moreader.data.download.AfterFinish
import app.moreader.data.download.DownloadManager
import app.moreader.data.download.DownloadSettings
import app.moreader.data.download.DownloadSettingsStore
import app.moreader.data.download.DownloadSort
import app.moreader.data.download.DownloadState
import app.moreader.data.download.FinishedDownloads
import app.moreader.data.phone.LinkResult
import app.moreader.data.phone.PhoneBooks
import app.moreader.data.phone.PhoneIds
import app.moreader.data.phone.PhoneLinker
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.flowOf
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
    /** The books added from this phone (ADR 0024), by item id; they are in [items] too. */
    val phoneBooks: Map<Long, PhoneBookEntity> = emptyMap(),
    /** What looking a phone book up on the server said, until it is dismissed. */
    val linkResult: LinkResult? = null,
) {
    /** What is on the device: the finished downloads and the phone's books. */
    val onPhone: List<DownloadEntity> get() = items.filter { it.state == DownloadState.COMPLETE }

    /** What is running, waiting or failed. */
    val unfinished: List<DownloadEntity> get() = items.filter { it.state != DownloadState.COMPLETE }

    /** What "Remove finished books" takes. */
    val finished: List<DownloadEntity>
        get() = items.filter { it.workId in finishedWorks && it.state == DownloadState.COMPLETE }

    /** Bytes of the server's downloads alone ("Remove all downloads" leaves the phone's books). */
    val downloadedBytes: Long get() = usedBytes - phoneBooks.values.sumOf { it.bytes }
}

/** A phone book as a row of the Downloads screen: always complete, its work id its own item id. */
private fun PhoneBookEntity.asRow(): DownloadEntity {
    val itemId = PhoneIds.itemId(id)
    return DownloadEntity(
        PhoneIds.SERVER_ID,
        0,
        itemId,
        itemId,
        kind,
        title,
        subtitle = author.ifEmpty { null },
        coverPath = null,
        state = DownloadState.COMPLETE,
        bytes = bytes,
        totalBytes = bytes,
        pageWidth = 0,
        error = null,
        createdAt = addedAt,
        completedAt = addedAt,
        openedAt = openedAt,
        removeWhenClosed = removeWhenClosed,
    )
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

/** The Downloads screen: what is on the device (downloads and phone books), its settings, delete one or all. */
class DownloadsViewModel(
    private val downloads: DownloadManager,
    private val settingsStore: DownloadSettingsStore,
    private val phone: PhoneBooks? = null,
    private val finished: FinishedDownloads? = null,
    private val linker: PhoneLinker? = null,
) : ViewModel() {
    private val linkResult = MutableStateFlow<LinkResult?>(null)
    private val phoneRows: Flow<List<PhoneBookEntity>> = phone?.observe() ?: flowOf(emptyList())

    private val busy = MutableStateFlow(Pair(false, null as Int?))

    val state: StateFlow<DownloadsState> =
        combine(
            downloads.observeAll(),
            settingsStore.flow,
            busy,
            downloads.observeFinishedWorkIds(),
            combine(phoneRows, linkResult, ::Pair),
        ) { items, settings, (checking, changed), finishedWorks, (books, linked) ->
            val rows = items + books.map { it.asRow() }
            DownloadsState(
                orderDownloads(rows, settings.sort),
                settings,
                rows.sumOf { it.bytes },
                checking,
                changed,
                downloads.freeBytes(),
                finishedWorks + books.filter { it.finished }.map { PhoneIds.itemId(it.id) },
                books.associateBy { PhoneIds.itemId(it.id) },
                linked,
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
        val books = state.value.phoneBooks
            .filterValues { it.finished }
            .keys
        viewModelScope.launch {
            downloads.removeFinished()
            books.forEach { phone?.delete(it) }
        }
    }

    fun delete(itemId: Long) {
        viewModelScope.launch {
            if (PhoneIds.isPhone(itemId)) phone?.delete(itemId) else downloads.delete(itemId)
        }
    }

    fun setPhoneBookFinished(
        itemId: Long,
        value: Boolean,
    ) {
        viewModelScope.launch { finished?.onPhoneBookFinished(itemId, value) }
    }

    /** "Look for this book on my server": sends its fingerprint, and links it when the server has it. */
    fun lookUp(itemId: Long) {
        val source = linker ?: return
        viewModelScope.launch { linkResult.value = source.link(itemId) }
    }

    fun dismissLinkResult() {
        linkResult.value = null
    }

    fun dismissCheck() {
        busy.value = busy.value.first to null
    }

    fun setCheckPhoneBooks(value: Boolean) {
        viewModelScope.launch { settingsStore.setCheckPhoneBooks(value) }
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
