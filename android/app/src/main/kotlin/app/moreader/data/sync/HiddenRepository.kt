package app.moreader.data.sync

import app.moreader.data.db.HiddenWorkEntity
import app.moreader.data.db.PersonalDao
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.map

/** Hiding works for this user (ADR 0014), offline first. Hiding is not a security boundary; the server decides access. */
class HiddenRepository(
    private val personal: PersonalDao,
    private val writer: SyncWriter,
    private val clock: () -> Long = { System.currentTimeMillis() / 1000 },
) {
    private val serverId get() = writer.serverId

    fun observeHiddenIds(): Flow<Set<Long>> = personal.observeHiddenIds(serverId).map { it.toSet() }

    suspend fun hiddenIds(): Set<Long> = personal.hiddenIds(serverId).toSet()

    suspend fun hide(workId: Long) {
        val now = clock()
        val current = personal.hidden(serverId, workId)
        if (current != null && !current.deleted) return
        personal.upsertHidden(HiddenWorkEntity(serverId, workId, current?.createdAt ?: now, now, deleted = false))
        writer.queue(OutboxKinds.HIDDEN_ADD, WorkOp.serializer(), WorkOp(workId), dedupeKey = "hidden:$workId")
    }

    suspend fun unhide(workId: Long) {
        val current = personal.hidden(serverId, workId) ?: return
        if (current.deleted) return
        personal.upsertHidden(current.copy(deleted = true, updatedAt = clock()))
        writer.queue(OutboxKinds.HIDDEN_REMOVE, WorkOp.serializer(), WorkOp(workId), dedupeKey = "hidden:$workId")
    }
}
