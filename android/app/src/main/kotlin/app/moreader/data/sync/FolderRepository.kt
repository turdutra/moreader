package app.moreader.data.sync

import androidx.annotation.StringRes
import app.moreader.R
import app.moreader.data.api.ApiException
import app.moreader.data.api.BadResponseException
import app.moreader.data.api.MoreaderApi
import app.moreader.data.db.CollectionEntity
import app.moreader.data.db.CollectionWorkEntity
import app.moreader.data.db.LibraryDao
import app.moreader.data.db.PersonalDao
import app.moreader.data.db.WorkEntity
import app.moreader.data.model.WorkSummary
import app.moreader.data.repo.Mappers
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import java.io.IOException

/** A folder as the Folders screen shows it. */
data class Folder(
    val id: Long,
    val parentId: Long?,
    val name: String,
    val description: String?,
    /** A reading list: its works keep the order they were put in. */
    val ordered: Boolean,
    /** `smart` folders hold a saved filter, evaluated by the server; they cannot be filled by hand. */
    val smart: Boolean,
    val workCount: Int,
    /** Created on this device and not yet known to the server. */
    val pending: Boolean,
    /** A smart folder's rules, as the server's filter JSON. */
    val filterJson: String? = null,
)

/** "Fiction / Fantasy": a folder by the names on its way from the top. A circle ends where it closes. */
fun folderPath(
    id: Long,
    name: (Long) -> String?,
    parent: (Long) -> Long?,
): String {
    val names = ArrayList<String>()
    val seen = HashSet<Long>()
    var at: Long? = id
    while (at != null && seen.add(at)) {
        names += name(at) ?: break
        at = parent(at)
    }
    return names.asReversed().joinToString(" / ")
}

/** What went wrong with a folder change the app can refuse on its own. */
class FolderException(
    message: String,
    @param:StringRes val textRes: Int,
    val args: List<Any> = emptyList(),
) : IllegalArgumentException(message)

/**
 * Folders and reading lists (ADR 0014), offline first: the tree and its works are mirrored in Room, every change is
 * written there and queued. A folder made offline has a negative id until the server answers.
 */
class FolderRepository(
    private val personal: PersonalDao,
    private val library: LibraryDao,
    private val writer: SyncWriter,
    private val api: MoreaderApi,
    private val mappers: Mappers,
    private val clock: () -> Long = { System.currentTimeMillis() / 1000 },
    private val cacheClock: () -> Long = System::currentTimeMillis,
) {
    private val serverId get() = writer.serverId
    private val idLock = Mutex()

    /** Temporary ids the server replaced while the app runs: something on screen may still name one. */
    private val created = MutableStateFlow<Map<Long, Long>>(emptyMap())

    fun onCreated(
        temporary: Long,
        real: Long,
    ) {
        created.update { it + (temporary to real) }
    }

    /** The id a folder has now: [id], or the server's for a folder that was made here and has reached it meanwhile. */
    private fun real(id: Long): Long = created.value[id] ?: id

    /** [real], for as long as it is watched: a folder on screen stays on screen when the server gives it its id. */
    fun observeId(id: Long): Flow<Long> = if (id >= 0) flowOf(id) else created.map { it[id] ?: id }.distinctUntilChanged()

    fun observeFolders(): Flow<List<Folder>> =
        personal.observeCollections(serverId).map { rows ->
            val sizes = personal.collectionSizes(serverId).associate { it.collectionId to it.works }
            rows.map { it.toFolder(sizes[it.id] ?: 0) }
        }

    /** What a smart folder held when the server last answered (its filter is evaluated there, nothing is mirrored). */
    private val smartWorks = MutableStateFlow<Map<Long, List<WorkSummary>>>(emptyMap())

    @OptIn(ExperimentalCoroutinesApi::class)
    fun observeWorks(collectionId: Long): Flow<List<WorkSummary>> =
        personal
            .observeCollections(serverId)
            .map { rows -> rows.firstOrNull { it.id == collectionId }?.kind == "smart" }
            .distinctUntilChanged()
            .flatMapLatest { smart ->
                if (smart) {
                    smartWorks.map { it[collectionId].orEmpty() }
                } else {
                    personal.observeCollectionWorks(serverId, collectionId).flatMapLatest { members ->
                        val ids = members.map { it.workId }
                        observeCached(ids).map { rows ->
                            val byId = rows.associateBy { it.id }
                            members.mapNotNull { byId[it.workId]?.let(mappers::toModel) }
                        }
                    }
                }
            }

    /** In parts: old Androids take at most 999 values in one query, and a folder may hold thousands of books. */
    private fun observeCached(ids: List<Long>): Flow<List<WorkEntity>> =
        if (ids.size <= QUERY_PART) {
            library.observeWorksByIds(serverId, ids)
        } else {
            combine(ids.chunked(QUERY_PART).map { library.observeWorksByIds(serverId, it) }) { parts ->
                parts.flatMap { it }
            }
        }

    /** The books of every folder by folder id; a smart folder's are what the server last answered. */
    fun observeMembers(): Flow<Map<Long, Set<Long>>> =
        combine(personal.observeAllCollectionWorks(serverId), smartWorks) { members, smart ->
            members.groupBy({ it.collectionId }, { it.workId }).mapValues { it.value.toSet() } +
                smart.mapValues { entry -> entry.value.mapTo(HashSet()) { it.id } }
        }

    /** The ids of a folder's works, in the folder's order (cached or not). */
    fun observeWorkIds(collectionId: Long): Flow<List<Long>> =
        personal.observeCollectionWorks(serverId, collectionId).map { rows -> rows.map { it.workId } }

    /** The folders (ids) the work is in. */
    fun observeFoldersOf(workId: Long): Flow<Set<Long>> = personal.observeCollectionsOfWork(serverId, workId).map { it.toSet() }

    suspend fun create(
        name: String,
        parentId: Long?,
        ordered: Boolean = false,
    ): Long {
        val clean = cleanName(name)
        val under = parentId?.let(::real)
        if (under != null) {
            val parent = personal.collection(serverId, under)
            if (parent == null || parent.deleted ||
                parent.kind == "smart"
            ) {
                throw FolderException("That folder cannot hold folders.", R.string.folder_refused_cannot_hold)
            }
            if (depthOf(parent) >=
                MAX_DEPTH
            ) {
                throw FolderException("Folders nest at most $MAX_DEPTH levels deep.", R.string.folder_refused_depth, listOf(MAX_DEPTH))
            }
        }
        val now = clock()
        // Two folders made at the same moment must not get the same temporary id: one at a time.
        return idLock.withLock {
            writer.together {
                val id = minOf(-1L, (personal.minCollectionId(serverId) ?: 0L) - 1)
                val siblings = personal.collections(serverId).count { it.parentId == under }
                personal.upsertCollection(
                    CollectionEntity(
                        serverId,
                        id,
                        under,
                        clean,
                        null,
                        "folder",
                        ordered,
                        "private",
                        null,
                        null,
                        siblings.toLong(),
                        now,
                        now,
                        false,
                    ),
                )
                writer.queue(
                    OutboxKinds.COLLECTION_CREATE,
                    CollectionCreateOp.serializer(),
                    CollectionCreateOp(id, clean, kind = "folder", ordered = ordered, parentId = under),
                )
                id
            }
        }
    }

    suspend fun rename(
        id: Long,
        name: String,
    ) = update(id, "name", JsonPrimitive(cleanName(name))) { it.copy(name = cleanName(name)) }

    /**
     * Renames a shelf (ADR 0036): a folder inside another is shown by its path, and a new name is its own, at the top of
     * the tree.
     */
    suspend fun renameShelf(
        id: Long,
        name: String,
    ): Unit =
        writer.together {
            rename(id, name)
            if (live(id).parentId != null) move(id, null)
        }

    /**
     * Deletes one shelf and no other (ADR 0036): the folders inside it move to the top here, and the one change that is
     * queued moves them on the server before it deletes ([CollectionIdOp.keepInside]). Its books stay on their row, for
     * the server to say when it is done, so that a refusal brings the shelf back with them.
     */
    suspend fun deleteShelf(id: Long): Unit =
        writer.together {
            val top = live(id)
            val now = clock()
            for (inner in personal.collections(serverId).filter { it.parentId == top.id && it.id != top.id && !it.deleted }) {
                personal.upsertCollection(inner.copy(parentId = null, updatedAt = now))
            }
            personal.upsertCollection(top.copy(deleted = true, updatedAt = now))
            writer.queue(OutboxKinds.COLLECTION_DELETE, CollectionIdOp.serializer(), CollectionIdOp(top.id, keepInside = true))
        }

    /** A new shelf with [workIds] on it: usable at once, also without the server. */
    suspend fun createShelf(
        name: String,
        workIds: List<Long> = emptyList(),
    ): Long {
        val id = create(name, parentId = null)
        if (workIds.isNotEmpty()) addWorks(id, workIds)
        return id
    }

    /** The id the server gave each shelf made here while the app runs. */
    val createdIds: Flow<Map<Long, Long>> get() = created

    suspend fun setOrdered(
        id: Long,
        ordered: Boolean,
    ) = update(id, "ordered", JsonPrimitive(ordered)) { it.copy(ordered = ordered) }

    suspend fun setDescription(
        id: Long,
        description: String?,
    ) = update(id, "description", description?.let(::JsonPrimitive) ?: JsonNull) { it.copy(description = description) }

    private suspend fun update(
        id: Long,
        field: String,
        value: JsonElement,
        change: (CollectionEntity) -> CollectionEntity,
    ): Unit = writer.together {
        val row = live(id)
        personal.upsertCollection(change(row).copy(updatedAt = clock()))
        writer.queue(
            OutboxKinds.COLLECTION_UPDATE,
            CollectionUpdateOp.serializer(),
            CollectionUpdateOp(row.id, JsonObject(mapOf(field to value))),
        )
    }

    /** Moves a folder into [parentId] (null: the top). Not into itself or one of its own subfolders. */
    suspend fun move(
        id: Long,
        parentId: Long?,
    ): Unit = writer.together {
        val row = live(id)
        val parent = parentId?.let { live(it) }
        if (parent != null) {
            if (parent.kind == "smart") throw FolderException("A smart folder cannot hold folders.", R.string.folder_refused_smart_parent)
            if (parent.id == row.id ||
                isInside(parent.id, row.id)
            ) {
                throw FolderException("A folder cannot move into itself.", R.string.folder_refused_into_itself)
            }
            if (depthOf(parent) + height(row.id) >
                MAX_DEPTH
            ) {
                throw FolderException("Folders nest at most $MAX_DEPTH levels deep.", R.string.folder_refused_depth, listOf(MAX_DEPTH))
            }
        }
        personal.upsertCollection(row.copy(parentId = parent?.id, updatedAt = clock()))
        writer.queue(OutboxKinds.COLLECTION_MOVE, CollectionMoveOp.serializer(), CollectionMoveOp(row.id, parent?.id))
    }

    /** Deletes the folder and everything under it (the works stay in the library). */
    suspend fun delete(id: Long): Unit =
        writer.together {
            val top = live(id).id
            val now = clock()
            val all = personal.collections(serverId)
            // Each once: two devices that moved two folders into each other leave a circle here until the server has settled it.
            val doomed = linkedSetOf(top)
            var next = listOf(top)
            while (next.isNotEmpty()) next = all.filter { it.parentId in next && doomed.add(it.id) }.map { it.id }
            for (d in doomed) {
                all.firstOrNull { it.id == d }?.let { personal.upsertCollection(it.copy(deleted = true, updatedAt = now)) }
                for (w in personal.collectionWorks(serverId, d)) personal.upsertCollectionWork(w.copy(deleted = true, updatedAt = now))
            }
            writer.queue(OutboxKinds.COLLECTION_DELETE, CollectionIdOp.serializer(), CollectionIdOp(top))
        }

    suspend fun addWorks(
        folderId: Long,
        workIds: List<Long>,
    ) {
        val queued = writer.together(wake = false) {
            val row = live(folderId)
            val id = row.id
            if (row.kind == "smart") throw FolderException("Works cannot be added to a smart folder.", R.string.folder_refused_smart_works)
            val now = clock()
            val existing = personal.collectionWorks(serverId, id)
            var next = (existing.maxOfOrNull { it.position } ?: -1L) + 1
            val inside = existing.mapTo(HashSet()) { it.workId }
            val fresh = workIds.distinct().filterNot { it in inside }
            personal.upsertCollectionWorkRows(fresh.map { CollectionWorkEntity(serverId, id, it, next++, now, now, deleted = false) })
            fresh.chunked(OutboxKinds.BATCH_SIZE).forEach {
                writer.queue(OutboxKinds.COLLECTION_WORKS_ADD, CollectionWorksOp.serializer(), CollectionWorksOp(id, it), wake = false)
            }
            fresh.isNotEmpty()
        }
        if (queued) writer.wake()
    }

    suspend fun removeWork(
        folderId: Long,
        workId: Long,
    ): Unit = writer.together {
        val id = live(folderId).id
        val row = personal.collectionWork(serverId, id, workId)
        if (row != null && !row.deleted) {
            personal.upsertCollectionWork(row.copy(deleted = true, updatedAt = clock()))
            writer.queue(OutboxKinds.COLLECTION_WORKS_REMOVE, CollectionWorkRemoveOp.serializer(), CollectionWorkRemoveOp(id, workId))
        }
    }

    /** Puts the works of a reading list in [orderedWorkIds] order (works not listed follow in their old order). */
    suspend fun reorder(
        folderId: Long,
        orderedWorkIds: List<Long>,
    ): Unit = writer.together {
        val row = live(folderId)
        val id = row.id
        if (!row.ordered) throw FolderException("Only a reading list has an order.", R.string.folder_refused_no_order)
        val now = clock()
        val members = personal.collectionWorks(serverId, id)
        val rank = orderedWorkIds.withIndex().associate { it.value to it.index }
        val sorted = members.sortedWith(compareBy({ rank[it.workId] ?: Int.MAX_VALUE }, { it.position }))
        sorted.forEachIndexed { index, m ->
            if (m.position !=
                index.toLong()
            ) {
                personal.upsertCollectionWork(m.copy(position = index.toLong(), updatedAt = now))
            }
        }
        writer.queue(
            OutboxKinds.COLLECTION_ORDER,
            CollectionWorksOp.serializer(),
            CollectionWorksOp(id, sorted.map { it.workId }),
            dedupeKey = "order:$id",
        )
    }

    /**
     * Loads the works of a folder from the server into the library cache so their titles and covers show (the
     * membership itself comes with the changes feed). Silent when offline.
     */
    suspend fun refreshWorks(id: Long) {
        if (id <= 0) return
        try {
            val smart = personal.collection(serverId, id)?.kind == "smart"
            val shown = mutableListOf<WorkSummary>()
            var offset = 0
            while (true) {
                val page = api.collectionWorks(id, PAGE, offset)
                val now = cacheClock()
                library.upsertWorks(page.items.map { mappers.toEntity(it, now) })
                if (smart) shown += page.items.map { mappers.toModel(mappers.toEntity(it, now)) }
                offset += page.items.size
                if (page.items.isEmpty() || offset >= page.total) break
            }
            if (smart) smartWorks.value = smartWorks.value + (id to shown)
        } catch (e: CancellationException) {
            throw e
        } catch (_: IOException) {
            // offline: what is cached shows
        } catch (_: ApiException) {
            // gone or not allowed: the next sync settles it
        } catch (_: BadResponseException) {
            // a server of another version: what is cached shows
        }
    }

    // ---- the tree ----

    private suspend fun live(id: Long): CollectionEntity =
        personal.collection(serverId, real(id))?.takeIf { !it.deleted }
            ?: throw FolderException("That folder is gone.", R.string.folder_refused_gone)

    private suspend fun depthOf(folder: CollectionEntity): Int {
        var depth = 1
        var parent = folder.parentId
        val all = personal.collections(serverId).associateBy { it.id }
        while (parent != null) {
            depth++
            parent = all[parent]?.parentId
            if (depth > MAX_DEPTH + 1) break
        }
        return depth
    }

    private suspend fun height(id: Long): Int {
        val children = personal.collections(serverId).groupBy { it.parentId }
        // Level by level, each folder once (see [delete]).
        val seen = hashSetOf(id)
        var level = listOf(id)
        var height = 0
        while (level.isNotEmpty()) {
            height++
            level = level.flatMap { children[it].orEmpty() }.filter { seen.add(it.id) }.map { it.id }
        }
        return height
    }

    private suspend fun isInside(
        candidate: Long,
        ancestor: Long,
    ): Boolean {
        val all = personal.collections(serverId).associateBy { it.id }
        var current: Long? = candidate
        var guard = 0
        while (current != null && guard++ <= MAX_DEPTH + 1) {
            if (current == ancestor) return true
            current = all[current]?.parentId
        }
        return false
    }

    private fun cleanName(name: String): String {
        val clean = name.trim()
        if (clean.isEmpty() ||
            clean.length > MAX_NAME
        ) {
            throw FolderException("A folder name is 1 to 200 characters.", R.string.folder_refused_name)
        }
        return clean
    }

    private fun CollectionEntity.toFolder(works: Int) =
        Folder(
            id = id,
            parentId = parentId,
            name = name,
            description = description,
            ordered = ordered,
            smart = kind == "smart",
            workCount = works,
            pending = id < 0,
            filterJson = filterJson.takeIf { kind == "smart" },
        )

    companion object {
        const val MAX_DEPTH = 8
        const val MAX_NAME = 200
        private const val PAGE = 200
        private const val QUERY_PART = 900
    }
}
