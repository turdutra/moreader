package app.moreader.data.library

import app.moreader.data.api.CreateCollectionRequestDto
import app.moreader.data.api.MoreaderApi
import app.moreader.data.db.CollectionEntity
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.model.WorkSummary
import app.moreader.data.sync.Folder
import app.moreader.data.sync.FolderRepository
import app.moreader.data.sync.OutboxKinds
import app.moreader.data.sync.folderPath
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map

/**
 * The reader's shelves and saved filters (ADR 0036): the normal and the smart folders of ADR 0014, as the Library shows
 * them. Everything works without the server but [saveFilter].
 */
class ShelfLibrary(
    private val folders: FolderRepository,
    private val db: MoreaderDatabase,
    private val api: MoreaderApi,
    private val serverId: Long,
    private val userId: Long,
) {
    val shelves: Flow<List<ShelfChoice>> = folders.observeFolders().map(::shelvesOf).distinctUntilChanged()

    val saved: Flow<List<SavedFilter>> =
        folders
            .observeFolders()
            .map { all ->
                all
                    .filter { it.smart && it.filterJson != null }
                    .map { SavedFilter(it.id, it.name, it.filterJson!!) }
                    .sortedBy { foldForSort(it.name) }
            }.distinctUntilChanged()

    /** The ids the server gave to shelves made here. */
    val created: Flow<Map<Long, Long>> get() = folders.createdIds

    /** Whether a change of a shelf has not reached the server, whose lists are behind until then. */
    val waiting: Flow<Boolean> =
        db
            .outbox()
            .observeWaitingKind(serverId, userId, SHELF_KINDS)
            .map { it > 0 }
            .distinctUntilChanged()

    /** What is on the shelves [ids]; emits when that changes. */
    fun members(ids: Set<Long>): Flow<Set<Pair<Long, Long>>> =
        folders
            .observeMembers()
            .map { all -> ids.flatMapTo(HashSet()) { id -> all[id].orEmpty().map { id to it } } as Set<Pair<Long, Long>> }
            .distinctUntilChanged()

    /** Whether the account's folders were ever pulled: before that, an unknown shelf is not a shelf that is gone. */
    suspend fun synced(): Boolean = (db.personal().syncState(serverId, userId)?.lastSyncAt ?: 0) > 0

    /** The books of a shelf in its order, as far as they are stored. */
    fun books(shelf: Long): Flow<List<WorkSummary>> = folders.observeWorks(shelf)

    fun bookIds(shelf: Long): Flow<List<Long>> = folders.observeWorkIds(shelf)

    /** Fetches the books of a shelf, so that they show without the server. Silent when offline. */
    suspend fun keep(shelf: Long) = folders.refreshWorks(shelf)

    suspend fun rename(
        id: Long,
        name: String,
    ) = folders.renameShelf(id, name)

    suspend fun setOrdered(
        id: Long,
        ordered: Boolean,
    ) = folders.setOrdered(id, ordered)

    suspend fun delete(id: Long) = folders.deleteShelf(id)

    /** A saved filter has no path and nothing inside: these are the folder's own. */
    suspend fun renameSaved(
        id: Long,
        name: String,
    ) = folders.rename(id, name)

    suspend fun deleteSaved(id: Long) = folders.delete(id)

    suspend fun remove(
        shelf: Long,
        workIds: List<Long>,
    ) = workIds.forEach { folders.removeWork(shelf, it) }

    /** Puts [workId] before ([delta] -1) or after (+1) its neighbour among the books on screen, [visible]. */
    suspend fun move(
        shelf: Long,
        order: List<Long>,
        visible: List<Long>,
        workId: Long,
        delta: Int,
    ) {
        val other = visible.getOrNull(visible.indexOf(workId) + delta) ?: return
        val next = order.toMutableList()
        if (!next.remove(workId)) return
        val at = next.indexOf(other)
        if (at < 0) return
        next.add(if (delta > 0) at + 1 else at, workId)
        folders.reorder(shelf, next)
    }

    /**
     * Keeps [filter] as a smart folder. Only with the server, which makes smart folders: the app has never queued one.
     * @throws java.io.IOException @throws app.moreader.data.api.ApiException
     */
    suspend fun saveFilter(
        name: String,
        filter: LibraryFilter,
    ) {
        val made = api.createCollection(CreateCollectionRequestDto(name = name.trim(), filter = filter.serverFilter(), kind = "smart"))
        db.personal().upsertCollection(
            CollectionEntity(
                serverId = serverId,
                id = made.id,
                parentId = made.parentId,
                name = made.name,
                description = made.description,
                kind = made.kind,
                ordered = made.ordered,
                visibility = made.visibility,
                filterJson = made.filter?.toString(),
                coverWorkId = made.coverWorkId,
                position = made.position,
                createdAt = made.createdAt,
                updatedAt = made.updatedAt,
                deleted = false,
            ),
        )
    }

    companion object {
        private val SHELF_KINDS =
            setOf(
                OutboxKinds.COLLECTION_CREATE,
                OutboxKinds.COLLECTION_UPDATE,
                OutboxKinds.COLLECTION_DELETE,
                OutboxKinds.COLLECTION_MOVE,
                OutboxKinds.COLLECTION_ORDER,
                OutboxKinds.COLLECTION_WORKS_ADD,
                OutboxKinds.COLLECTION_WORKS_REMOVE,
            )

        /** The normal folders as shelves, by their paths. */
        fun shelvesOf(all: List<Folder>): List<ShelfChoice> {
            val byId = all.associateBy { it.id }
            return all
                .filterNot { it.smart }
                .map { folder ->
                    ShelfChoice(
                        folder.id,
                        folderPath(folder.id, { byId[it]?.name }, { byId[it]?.parentId }),
                        folder.workCount,
                        folder.ordered,
                        parentId = folder.parentId?.takeIf { it in byId },
                    )
                }.sortedWith(compareBy({ foldForSort(it.name) }, { it.id }))
        }
    }
}

/**
 * The filter without what is no longer there: a shelf made here gets the server's id, a deleted one is left out, as the
 * server leaves it out of the default filter. A saved filter is not made wider by that: it is marked [LibraryFilter.shelfGone].
 */
fun LibraryFilter.onShelves(
    known: Set<Long>,
    created: Map<Long, Long>,
    synced: Boolean,
): LibraryFilter {
    fun there(id: Long) = id in known || (id > 0 && !synced)
    if (rule != null) {
        return copy(shelves = now(known, created, synced), shelfGone = !shelvesNamed(rule.json).all { there(created[it] ?: it) })
    }
    if (shelves.isEmpty()) return this
    val now = now(known, created, synced)
    return if (now == shelves) this else copy(shelves = now, shelfGone = shelfGone || (savedFrom && now.size < shelves.size))
}

private fun LibraryFilter.now(
    known: Set<Long>,
    created: Map<Long, Long>,
    synced: Boolean,
) = shelves.map { created[it] ?: it }.filterTo(HashSet()) { it in known || (it > 0 && !synced) }
