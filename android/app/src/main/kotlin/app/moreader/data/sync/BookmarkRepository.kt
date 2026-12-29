package app.moreader.data.sync

import app.moreader.data.db.AnnotationEntity
import app.moreader.data.db.PersonalDao
import app.moreader.data.phone.PhoneIds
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

    private fun ownerOf(itemId: Long) = if (PhoneIds.isPhone(itemId)) PhoneIds.SERVER_ID else serverId

    /** The phone's first: a book that was a download keeps the ids the server item's rows have (ADR 0030). */
    private suspend fun rowOf(id: String) = personal.annotation(PhoneIds.SERVER_ID, id) ?: personal.annotation(serverId, id)

    fun observe(itemId: Long): Flow<List<Bookmark>> =
        personal.observeBookmarks(ownerOf(itemId), itemId).map { rows ->
            rows.mapNotNull { r -> r.page?.let { Bookmark(r.id, it, r.note) } }
        }

    /** Adds a bookmark on [page] (1-based) unless the page has one, in which case it is removed. Returns true when added. */
    suspend fun toggle(
        itemId: Long,
        page: Int,
        pages: Int,
    ): Boolean =
        writer.together(wake = !PhoneIds.isPhone(itemId)) {
            val existing = personal.bookmarks(ownerOf(itemId), itemId).firstOrNull { it.page == page }
            if (existing != null) removed(existing) else added(itemId, page, pages)
            existing == null
        }

    private suspend fun added(
        itemId: Long,
        page: Int,
        pages: Int,
    ) {
        val id = newId()
        val now = clock()
        val locator = JsonObject(mapOf("type" to JsonPrimitive("comic"), "page" to JsonPrimitive(page), "pages" to JsonPrimitive(pages)))
        personal.upsertAnnotation(
            AnnotationEntity(ownerOf(itemId), id, itemId, "bookmark", locator.toString(), page, null, null, now, now, deleted = false),
        )
        if (PhoneIds.isPhone(itemId)) return
        writer.queue(OutboxKinds.BOOKMARK_CREATE, BookmarkCreateOp.serializer(), BookmarkCreateOp(itemId, id, page, pages))
    }

    suspend fun remove(id: String): Unit = writer.together { rowOf(id)?.let { removed(it) } }

    private suspend fun removed(row: AnnotationEntity) {
        personal.upsertAnnotation(row.copy(deleted = true, updatedAt = clock()))
        if (row.serverId == PhoneIds.SERVER_ID) return
        writer.queue(OutboxKinds.BOOKMARK_DELETE, BookmarkIdOp.serializer(), BookmarkIdOp(row.id))
    }

    suspend fun setNote(
        id: String,
        note: String?,
    ): Unit = writer.together {
        rowOf(id)?.let { row ->
            personal.upsertAnnotation(row.copy(note = note?.ifBlank { null }, updatedAt = clock()))
            if (row.serverId != PhoneIds.SERVER_ID) {
                writer.queue(
                    OutboxKinds.BOOKMARK_UPDATE,
                    BookmarkUpdateOp.serializer(),
                    BookmarkUpdateOp(id, JsonObject(mapOf("note" to (note?.ifBlank { null }?.let(::JsonPrimitive) ?: JsonNull)))),
                )
            }
        }
    }
}
