package app.moreader.data.download

import app.moreader.data.phone.PhoneBooks
import app.moreader.data.phone.PhoneIds
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

/** The downloads of a book the user just finished. */
data class FinishedDownload(
    val workId: Long,
    val title: String,
    val itemIds: List<Long>,
    val bytes: Long,
)

/**
 * "After finishing a book" (ADR 0015, amendment 2). When the user marks a downloaded book as finished: **Ask** puts it
 * in [ask] for a dialog, **Remove** in [undo] for a snackbar (nothing is deleted until the snackbar is gone), **Keep**
 * does nothing. A book that is open goes when it is closed ([DownloadManager.delete]).
 */
class FinishedDownloads(
    private val downloads: DownloadManager,
    private val preference: suspend () -> AfterFinish,
    private val remember: suspend (AfterFinish) -> Unit,
    /** Books from the phone follow the same setting (ADR 0024). */
    private val phone: PhoneBooks? = null,
) {
    private val asking = MutableStateFlow<List<FinishedDownload>>(emptyList())
    private val pending = MutableStateFlow<List<FinishedDownload>>(emptyList())
    private val lock = Mutex()

    /** The questions waiting for an answer, the oldest first. */
    val ask: StateFlow<List<FinishedDownload>> = asking

    /** The removals that can still be undone, the oldest first. */
    val undo: StateFlow<List<FinishedDownload>> = pending

    /** The user marked [workId] as finished, or took that back. */
    suspend fun onFinishedChanged(
        workId: Long,
        finished: Boolean,
    ) = lock.withLock {
        asking.update { list -> list.filterNot { it.workId == workId } }
        pending.update { list -> list.filterNot { it.workId == workId } }
        val rows = downloads.rowsOfWork(workId)
        if (rows.isEmpty()) return@withLock
        if (!finished) {
            rows.forEach { downloads.keep(it.itemId) }
            return@withLock
        }
        val choice = preference()
        if (choice == AfterFinish.Keep) return@withLock
        val removal = downloads.removalOf(setOf(workId))
        // Nothing of it is complete yet: nothing to ask about.
        if (removal.itemIds.isEmpty()) return@withLock
        val entry = FinishedDownload(workId, rows.first().title, removal.itemIds, removal.bytes)
        if (choice == AfterFinish.Ask) asking.update { it + entry } else pending.update { it + entry }
    }

    /** The user marked a book from the phone as finished, or took that back. */
    suspend fun onPhoneBookFinished(
        itemId: Long,
        finished: Boolean,
    ) = lock.withLock {
        val books = phone ?: return@withLock
        books.setFinished(itemId, finished)
        asking.update { list -> list.filterNot { it.workId == itemId } }
        pending.update { list -> list.filterNot { it.workId == itemId } }
        if (!finished) {
            books.keep(itemId)
            return@withLock
        }
        val choice = preference()
        if (choice == AfterFinish.Keep) return@withLock
        val book = books.get(itemId) ?: return@withLock
        val entry = FinishedDownload(itemId, book.title, listOf(itemId), book.bytes)
        if (choice == AfterFinish.Ask) asking.update { it + entry } else pending.update { it + entry }
    }

    /** The answer to the oldest question; [dontAskAgain] makes it the setting. */
    suspend fun answer(
        remove: Boolean,
        dontAskAgain: Boolean,
    ) {
        val entry = take(asking) ?: return
        withContext(NonCancellable) {
            if (dontAskAgain) remember(if (remove) AfterFinish.Remove else AfterFinish.Keep)
            if (remove) delete(entry)
        }
    }

    /** "Undo" on the snackbar: the files stay. */
    suspend fun undo(entry: FinishedDownload) {
        lock.withLock { pending.update { list -> list - entry } }
    }

    /** The snackbar is gone: now the files go. */
    suspend fun commit(entry: FinishedDownload) {
        val taken = lock.withLock {
            (entry in pending.value).also { pending.update { list -> list - entry } }
        }
        if (taken) withContext(NonCancellable) { delete(entry) }
    }

    private suspend fun take(from: MutableStateFlow<List<FinishedDownload>>): FinishedDownload? =
        lock.withLock {
            val first = from.value.firstOrNull() ?: return@withLock null
            from.update { it - first }
            first
        }

    private suspend fun delete(entry: FinishedDownload) {
        // Looked at again now: one that started over since the question is not thrown away.
        for (id in entry.itemIds) {
            if (!PhoneIds.isPhone(id)) {
                downloads.deleteIfComplete(id)
            } else if (phone?.get(id)?.finished == true) {
                phone.delete(id)
            }
        }
    }
}
