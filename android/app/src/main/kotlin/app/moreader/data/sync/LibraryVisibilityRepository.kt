package app.moreader.data.sync

import app.moreader.data.api.MoreaderApi
import app.moreader.data.db.LibraryEntity
import app.moreader.data.db.VisibilityDao
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.update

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
 * what is cached is filtered here, by the `library_ids` the works list and detail give each work.
 */
class LibraryVisibilityRepository(
    private val dao: VisibilityDao,
    private val writer: SyncWriter,
    private val api: MoreaderApi,
) {
    private val serverId get() = writer.serverId

    private val _sent = MutableStateFlow(0)

    /** Counts the choices the server has taken: lists that came from the server are stale then. */
    val sent: StateFlow<Int> = _sent

    fun onSent() = _sent.update { it + 1 }

    fun observeLibraries(): Flow<List<MyLibrary>> =
        combine(dao.observeLibraries(serverId), dao.observeHiddenLibraries(serverId)) { libraries, hidden ->
            val off = hidden.toSet()
            libraries.map { MyLibrary(it.id, it.name, it.workCount, shown = it.id !in off) }
        }

    fun observeHiddenLibraryIds(): Flow<Set<Long>> = dao.observeHiddenLibraries(serverId).map { it.toSet() }.distinctUntilChanged()

    /** The works to leave out of lists: everything known of them is in unticked libraries. */
    fun observeExcludedWorkIds(): Flow<Set<Long>> = dao.observeExcludedWorks(serverId).map { it.toSet() }.distinctUntilChanged()

    suspend fun setShown(
        libraryId: Long,
        shown: Boolean,
    ): Unit = writer.together {
        val current = dao.hiddenLibraries(serverId).toSet()
        val next = (if (shown) current - libraryId else current + libraryId).sorted()
        if (next.toSet() != current) {
            dao.replaceHiddenLibraries(serverId, next)
            writer.queue(OutboxKinds.LIBRARIES_PUT, LibrariesPutOp.serializer(), LibrariesPutOp(next), dedupeKey = "libraries")
        }
    }

    /**
     * For the settings screen: the libraries and the server's choice, unless one made here has not reached the server or
     * was made while the answer was on its way.
     * @throws java.io.IOException @throws app.moreader.data.api.ApiException
     */
    suspend fun refresh() {
        dao.replaceLibraries(serverId, api.librarySummaries().map { LibraryEntity(serverId, it.id, it.name, it.workCount) })
        val before = dao.hiddenLibraries(serverId)
        val theirs = api.myLibraries().hiddenLibraryIds
        writer.together(wake = false) {
            val waiting = writer.waitingKind(setOf(OutboxKinds.LIBRARIES_PUT))
            if (!waiting && dao.hiddenLibraries(serverId) == before) dao.replaceHiddenLibraries(serverId, theirs)
        }
    }
}
