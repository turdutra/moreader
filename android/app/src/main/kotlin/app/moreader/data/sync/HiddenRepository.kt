package app.moreader.data.sync

import app.moreader.data.db.HiddenWorkEntity
import app.moreader.data.db.PersonalDao
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.update

/** Runs a block in one database transaction. */
typealias Transaction = suspend (suspend () -> Unit) -> Unit

/** Hiding works for this user (ADR 0014), offline first. Hiding is not a security boundary; the server decides access. */
class HiddenRepository(
    private val personal: PersonalDao,
    private val writer: SyncWriter,
    private val clock: () -> Long = { System.currentTimeMillis() / 1000 },
) {
    private val serverId get() = writer.serverId

    private val _sent = MutableStateFlow(0)

    /** Counts the batches the server has taken: lists that came from the server are stale then. */
    val sent: StateFlow<Int> = _sent

    fun onSent() = _sent.update { it + 1 }

    fun observeHiddenIds(): Flow<Set<Long>> = personal.observeHiddenIds(serverId).map { it.toSet() }

    /** The series with a hidden book, as far as the books stored here say. */
    fun observeSeriesWithHidden(): Flow<Set<Long>> = personal.observeSeriesWithHidden(serverId).map { it.toSet() }

    /** The series with a book stored here that is not hidden. */
    fun observeSeriesWithVisible(): Flow<Set<Long>> = personal.observeSeriesWithVisible(serverId).map { it.toSet() }

    /** Whether a hide or unhide has not reached the server yet. */
    suspend fun pending(): Boolean =
        writer.waitingKind(
            setOf(OutboxKinds.HIDDEN_ADD, OutboxKinds.HIDDEN_REMOVE, OutboxKinds.HIDDEN_ADD_BATCH, OutboxKinds.HIDDEN_REMOVE_BATCH),
        )

    suspend fun hiddenIds(): Set<Long> = personal.hiddenIds(serverId).toSet()

    suspend fun hide(workId: Long): Unit =
        writer.together {
            val now = clock()
            val current = personal.hidden(serverId, workId)
            if (current == null || current.deleted) {
                personal.upsertHidden(HiddenWorkEntity(serverId, workId, current?.createdAt ?: now, now, deleted = false))
                writer.queue(OutboxKinds.HIDDEN_ADD, WorkOp.serializer(), WorkOp(workId), dedupeKey = "hidden:$workId")
            }
        }

    suspend fun unhide(workId: Long): Unit =
        writer.together {
            val current = personal.hidden(serverId, workId)
            if (current != null && !current.deleted) {
                personal.upsertHidden(current.copy(deleted = true, updatedAt = clock()))
                writer.queue(OutboxKinds.HIDDEN_REMOVE, WorkOp.serializer(), WorkOp(workId), dedupeKey = "hidden:$workId")
            }
        }

    /**
     * Hides many at once: one transaction here, one request per [OutboxKinds.BATCH_SIZE] later. Returns those that
     * were not hidden before (what Undo takes back).
     */
    suspend fun hideAll(workIds: Collection<Long>): List<Long> = setAll(workIds, hidden = true)

    /** Unhides those of [workIds] that are hidden and returns them. */
    suspend fun unhideAll(workIds: Collection<Long>): List<Long> = setAll(workIds, hidden = false)

    private suspend fun setAll(
        workIds: Collection<Long>,
        hidden: Boolean,
    ): List<Long> {
        val changed =
            writer.together(wake = false) {
                val now = clock()
                val rows = personal.hiddenRows(serverId).associateBy { it.workId }
                val changed = workIds.distinct().filter { id -> (rows[id]?.deleted == false) != hidden }
                personal.upsertHiddenRows(
                    changed.map { HiddenWorkEntity(serverId, it, rows[it]?.createdAt ?: now, now, deleted = !hidden) },
                )
                val kind = if (hidden) OutboxKinds.HIDDEN_ADD_BATCH else OutboxKinds.HIDDEN_REMOVE_BATCH
                changed.chunked(OutboxKinds.BATCH_SIZE).forEach {
                    writer.queue(kind, WorksOp.serializer(), WorksOp(it), wake = false)
                }
                changed
            }
        if (changed.isNotEmpty()) writer.wake()
        return changed
    }
}
