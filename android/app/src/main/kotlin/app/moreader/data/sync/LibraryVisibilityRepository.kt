package app.moreader.data.sync

import app.moreader.data.api.MoreaderApi
import app.moreader.data.db.LibraryEntity
import app.moreader.data.db.VisibilityDao
import app.moreader.data.db.WorkLibraryEntity
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

/** A library the user may use, and whether they want to see it. */
data class MyLibrary(
    val id: Long,
    val name: String,
    val workCount: Long,
    val shown: Boolean,
)

/**
 * The libraries the user chose not to see (ADR 0014, "My libraries"), offline first: a tick is written to Room and
 * queued on the outbox. Like hiding it is not a security boundary. The server leaves those books out of its lists;
 * for what is cached the app needs to know which libraries each work is in, which the works list does not say, so it
 * asks per library ([refreshWorks]): when the settings screen opens, and after a pull while something is unticked.
 */
class LibraryVisibilityRepository(
    private val dao: VisibilityDao,
    private val writer: SyncWriter,
    private val api: MoreaderApi,
    private val clock: () -> Long = System::currentTimeMillis,
) {
    private val serverId get() = writer.serverId
    private val refreshLock = Mutex()
    private var refreshedAt = 0L
    private var refreshedFor: List<Long>? = null

    private val _sent = MutableStateFlow(0)

    /** Counts the choices the server has taken: lists that came from the server are stale then. */
    val sent: StateFlow<Int> = _sent

    fun onSent() = _sent.update { it + 1 }

    fun observeLibraries(): Flow<List<MyLibrary>> =
        combine(dao.observeLibraries(serverId), dao.observeHiddenLibraries(serverId)) { libraries, hidden ->
            val off = hidden.toSet()
            libraries.map { MyLibrary(it.id, it.name, it.workCount, shown = it.id !in off) }
        }

    /** The works to leave out of lists: everything known of them is in unticked libraries. */
    fun observeExcludedWorkIds(): Flow<Set<Long>> = dao.observeExcludedWorks(serverId).map { it.toSet() }.distinctUntilChanged()

    suspend fun setShown(
        libraryId: Long,
        shown: Boolean,
    ) {
        val current = dao.hiddenLibraries(serverId).toSet()
        val next = (if (shown) current - libraryId else current + libraryId).sorted()
        if (next.toSet() == current) return
        dao.replaceHiddenLibraries(serverId, next)
        writer.queue(OutboxKinds.LIBRARIES_PUT, LibrariesPutOp.serializer(), LibrariesPutOp(next), dedupeKey = "libraries")
    }

    /**
     * For the settings screen: the libraries, the server's choice (unless one of ours still waits), and the works per
     * library. @throws java.io.IOException @throws app.moreader.data.api.ApiException
     */
    suspend fun refresh(waiting: suspend () -> Boolean = { false }) {
        refreshLibraries()
        val mine = api.myLibraries().hiddenLibraryIds
        if (!waiting()) dao.replaceHiddenLibraries(serverId, mine)
        refreshWorks()
    }

    /** After a pull: nothing to do while everything is ticked; otherwise at most hourly, or when the choice changed. */
    suspend fun afterSync(resynced: Boolean) {
        if (resynced) refreshedFor = null
        val hidden = dao.hiddenLibraries(serverId)
        if (hidden.isEmpty()) return
        if (hidden == refreshedFor && clock() - refreshedAt < REFRESH_MS) return
        refreshLibraries()
        refreshWorks()
    }

    private suspend fun refreshLibraries() {
        dao.replaceLibraries(serverId, api.librarySummaries().map { LibraryEntity(serverId, it.id, it.name, it.workCount) })
    }

    /** Which works each library holds. All or nothing: a half answer would hide works that are elsewhere too. */
    private suspend fun refreshWorks() =
        refreshLock.withLock {
            val hidden = dao.hiddenLibraries(serverId)
            val rows = mutableListOf<WorkLibraryEntity>()
            for (library in dao.libraries(serverId)) {
                var offset = 0
                do {
                    val page = api.libraryWorks(library.id, PAGE, offset)
                    page.items.forEach { rows += WorkLibraryEntity(serverId, it.id, library.id) }
                    offset += page.items.size
                } while (page.items.isNotEmpty() && offset < page.total)
            }
            dao.replaceWorkLibraries(serverId, rows)
            refreshedFor = hidden
            refreshedAt = clock()
        }

    private companion object {
        const val PAGE = 200
        const val REFRESH_MS = 60L * 60 * 1000
    }
}
