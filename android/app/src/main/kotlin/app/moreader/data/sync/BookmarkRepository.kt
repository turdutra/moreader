package app.moreader.data.sync

import app.moreader.data.db.AnnotationEntity
import app.moreader.data.db.PersonalDao
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.map
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import java.util.UUID

/** A comic page bookmark. */
data class Bookmark(
    val id: String,
    /** 1-based. */
    val page: Int,
    val note: String?,
)

/** Comic page bookmarks (ADR 0014), offline first. The id is a UUID made here, so a retried create is harmless. */
class BookmarkRepository(
    private val personal: PersonalDao,
    private val writer: SyncWriter,
    private val clock: () -> Long = { System.currentTimeMillis() / 1000 },
    private val newId: () -> String = { UUID.randomUUID().toString() },
) {
    private val serverId get() = writer.serverId

    fun observe(itemId: Long): Flow<List<Bookmark>> =
        personal.observeBookmarks(serverId, itemId).map { rows -> rows.mapNotNull { r -> r.page?.let { Bookmark(r.id, it, r.note) } } }

    /** Adds a bookmark on [page] (1-based) unless the page has one, in which case it is removed. Returns true when added. */
    suspend fun toggle(
        itemId: Long,
        page: Int,
        pages: Int,
    ): Boolean {
        val existing = personal.bookmarks(serverId, itemId).firstOrNull { it.page == page }
        if (existing != null) {
            remove(existing.id)
            return false
        }
        val id = newId()
        val now = clock()
        val locator = JsonObject(mapOf("type" to JsonPrimitive("comic"), "page" to JsonPrimitive(page), "pages" to JsonPrimitive(pages)))
        personal.upsertAnnotation(
            AnnotationEntity(serverId, id, itemId, "bookmark", locator.toString(), page, null, null, now, now, deleted = false),
        )
        writer.queue(OutboxKinds.BOOKMARK_CREATE, BookmarkCreateOp.serializer(), BookmarkCreateOp(itemId, id, page, pages))
        return true
    }

    suspend fun remove(id: String) {
        val row = personal.annotation(serverId, id) ?: return
        personal.upsertAnnotation(row.copy(deleted = true, updatedAt = clock()))
        writer.queue(OutboxKinds.BOOKMARK_DELETE, BookmarkIdOp.serializer(), BookmarkIdOp(id))
    }

    suspend fun setNote(
        id: String,
        note: String?,
    ) {
        val row = personal.annotation(serverId, id) ?: return
        personal.upsertAnnotation(row.copy(note = note?.ifBlank { null }, updatedAt = clock()))
        writer.queue(
            OutboxKinds.BOOKMARK_UPDATE,
            BookmarkUpdateOp.serializer(),
            BookmarkUpdateOp(id, JsonObject(mapOf("note" to (note?.ifBlank { null }?.let(::JsonPrimitive) ?: JsonNull)))),
        )
    }
}
