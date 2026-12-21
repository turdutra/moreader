package app.moreader.data.sync

import app.moreader.data.db.PersonalDao
import app.moreader.data.db.ReadEntity
import app.moreader.data.db.ReviewEntity
import app.moreader.data.model.ReadStatus
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import java.time.LocalDate
import java.time.ZoneOffset

/** The user's own rating and review of a work. */
data class MyReview(
    /** 1 to 10 (half stars), or null. */
    val ratingHalfStars: Int?,
    val body: String,
    val isPrivate: Boolean,
)

/** One time the user read, wants to read or dropped a work. */
data class MyRead(
    /** Negative while it exists only on this device. */
    val id: Long,
    val status: ReadStatus,
    val startedOn: String?,
    val finishedOn: String?,
)

/**
 * Ratings, reviews and reads (ADR 0006: they belong to the work), offline first: every change is written to Room and
 * queued on the outbox, the screens read Room.
 */
class ShelfRepository(
    private val personal: PersonalDao,
    private val writer: SyncWriter,
    /** Unix seconds. */
    private val clock: () -> Long = { System.currentTimeMillis() / 1000 },
) {
    private val serverId get() = writer.serverId
    private val readLock = Mutex()

    fun observeReview(workId: Long): Flow<MyReview?> =
        personal.observeReview(serverId, workId).map { row ->
            row?.takeIf { !it.deleted }?.let { MyReview(it.ratingHalfStars, it.body, it.isPrivate) }
        }

    fun observeReads(workId: Long): Flow<List<MyRead>> =
        personal.observeReads(serverId, workId).map { rows ->
            rows.map { MyRead(it.id, ReadStatus.entries.byWire(it.status), it.startedOn, it.finishedOn) }
        }

    /** The rating (1 to 10 half stars, null clears it) keeping the text; with no text and no rating the review goes. */
    suspend fun setRating(
        workId: Long,
        halfStars: Int?,
    ) {
        val current = personal.review(serverId, workId)?.takeIf { !it.deleted }
        saveReview(workId, halfStars, current?.body.orEmpty(), current?.isPrivate ?: false)
    }

    /** Replaces the review. A review needs a rating or some text: with neither it is deleted. */
    suspend fun saveReview(
        workId: Long,
        halfStars: Int?,
        body: String,
        isPrivate: Boolean,
    ) {
        require(halfStars == null || halfStars in 1..10) { "rating out of range" }
        val now = clock()
        val current = personal.review(serverId, workId)
        if (halfStars == null && body.isBlank()) {
            if (current != null && !current.deleted) {
                personal.upsertReview(current.copy(deleted = true, updatedAt = now))
                writer.queue(OutboxKinds.REVIEW_DELETE, WorkOp.serializer(), WorkOp(workId), dedupeKey = "review:$workId")
            }
            return
        }
        personal.upsertReview(
            ReviewEntity(serverId, workId, halfStars, body, isPrivate, current?.createdAt ?: now, now, deleted = false),
        )
        writer.queue(
            OutboxKinds.REVIEW_PUT,
            ReviewPutOp.serializer(),
            ReviewPutOp(workId, body, isPrivate, halfStars?.toLong()),
            dedupeKey = "review:$workId",
        )
    }

    /**
     * Sets where the user is with the book. Moving between "want" and "reading" changes the open read; "finished" and
     * "dropped" close it; starting again after one of those makes a new read (the server allows one open read per work).
     */
    suspend fun setStatus(
        workId: Long,
        status: ReadStatus,
        today: String = LocalDate.now(ZoneOffset.UTC).toString(),
    ) = readLock.withLock { setStatusLocked(workId, status, today) }

    private suspend fun setStatusLocked(
        workId: Long,
        status: ReadStatus,
        today: String,
    ) {
        if (status == ReadStatus.Unknown) return
        val now = clock()
        val open = personal.readsOf(serverId, workId).firstOrNull { it.status == "want" || it.status == "reading" }
        if (open != null) {
            if (open.status == status.wire) return
            val startedOn = open.startedOn ?: today.takeIf { status == ReadStatus.Reading || status == ReadStatus.Finished }
            val finishedOn = today.takeIf { status == ReadStatus.Finished }
            val fields = mutableMapOf<String, kotlinx.serialization.json.JsonElement>("status" to JsonPrimitive(status.wire))
            if (status == ReadStatus.Reading && open.startedOn == null) fields["started_on"] = JsonPrimitive(today)
            if (status == ReadStatus.Finished) fields["finished_on"] = JsonPrimitive(today)
            personal.upsertRead(
                open.copy(
                    status = status.wire,
                    startedOn = if (status == ReadStatus.Want) null else startedOn,
                    finishedOn = finishedOn,
                    updatedAt = now,
                ),
            )
            writer.queue(OutboxKinds.READ_UPDATE, ReadUpdateOp.serializer(), ReadUpdateOp(open.id, JsonObject(fields)))
        } else {
            val id = minOf(-1L, (personal.minReadId(serverId) ?: 0L) - 1)
            val startedOn = today.takeIf { status == ReadStatus.Reading }
            val finishedOn = today.takeIf { status == ReadStatus.Finished }
            personal.upsertRead(
                ReadEntity(serverId, id, workId, status.wire, startedOn, finishedOn, null, now, now, deleted = false),
            )
            writer.queue(
                OutboxKinds.READ_CREATE,
                ReadCreateOp.serializer(),
                ReadCreateOp(id, workId, status, startedOn, finishedOn),
            )
        }
    }

    suspend fun deleteRead(readId: Long) {
        val row = personal.read(serverId, readId) ?: return
        personal.upsertRead(row.copy(deleted = true, updatedAt = clock()))
        writer.queue(OutboxKinds.READ_DELETE, ReadDeleteOp.serializer(), ReadDeleteOp(readId))
    }

    /** Clears a date of a read (a `null` in the PATCH). */
    suspend fun clearFinishedOn(readId: Long) {
        val row = personal.read(serverId, readId) ?: return
        personal.upsertRead(row.copy(finishedOn = null, updatedAt = clock()))
        writer.queue(
            OutboxKinds.READ_UPDATE,
            ReadUpdateOp.serializer(),
            ReadUpdateOp(readId, JsonObject(mapOf("finished_on" to JsonNull))),
        )
    }
}

internal fun List<ReadStatus>.byWire(wire: String): ReadStatus = firstOrNull { it.wire == wire } ?: ReadStatus.Unknown
