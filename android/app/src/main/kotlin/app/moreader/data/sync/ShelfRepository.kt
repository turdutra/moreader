package app.moreader.data.sync

import app.moreader.data.db.PersonalDao
import app.moreader.data.db.ReadEntity
import app.moreader.data.db.ReviewEntity
import app.moreader.data.journal.FinishForm
import app.moreader.data.journal.FinishMode
import app.moreader.data.model.ReadFormat
import app.moreader.data.model.ReadStatus
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import java.time.LocalDate
import java.time.YearMonth
import java.time.ZoneOffset

/** The user's own rating and review of a work. */
data class MyReview(
    /** 1 to 10 (half stars), or null. */
    val ratingHalfStars: Int?,
    val body: String,
)

/** One time the user read, wants to read or dropped a work. */
data class MyRead(
    /** Negative while it exists only on this device. */
    val id: Long,
    val status: ReadStatus,
    val startedOn: String?,
    val finishedOn: String?,
    /** `ebook`, `audiobook` or null. */
    val formatHint: String? = null,
)

/** A read as typed in the reading history. */
data class ReadDraft(
    val status: ReadStatus,
    val startedOn: String? = null,
    val finishedOn: String? = null,
    val formatHint: ReadFormat? = null,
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
    /**
     * The user changed whether a work is finished, here on this device (not through a pull): every such change of the
     * app goes through this class.
     */
    private val onFinishedChanged: suspend (workId: Long, finished: Boolean) -> Unit = { _, _ -> },
) {
    private val serverId get() = writer.serverId
    private val readLock = Mutex()

    fun observeReview(workId: Long): Flow<MyReview?> =
        personal.observeReview(serverId, workId).map { row ->
            row?.takeIf { !it.deleted }?.let { MyReview(it.ratingHalfStars, it.body) }
        }

    /** Whether this device knows anything about the user's review (also that it was removed). */
    fun observeReviewKnown(workId: Long): Flow<Boolean> = personal.observeReview(serverId, workId).map { it != null }

    fun observeReadsKnown(workId: Long): Flow<Boolean> = personal.observeHasReadRows(serverId, workId)

    fun observeReads(workId: Long): Flow<List<MyRead>> =
        personal.observeReads(serverId, workId).map { rows ->
            rows.newestFirst().map { MyRead(it.id, ReadStatus.entries.byWire(it.status), it.startedOn, it.finishedOn, it.formatHint) }
        }

    /** The rating (1 to 10 half stars, null clears it) keeping the text; with no text and no rating the review goes. */
    suspend fun setRating(
        workId: Long,
        halfStars: Int?,
    ): Unit = writer.together {
        val row = personal.review(serverId, workId)
        if (row == null && halfStars == null) {
            // Rated elsewhere and not pulled yet: the server is told all the same.
            val now = clock()
            personal.upsertReview(ReviewEntity(serverId, workId, null, "", true, now, now, deleted = true))
            writer.queue(OutboxKinds.REVIEW_DELETE, WorkOp.serializer(), WorkOp(workId), dedupeKey = "review:$workId")
        } else {
            storeReview(workId, halfStars, row?.takeIf { !it.deleted }?.body.orEmpty())
        }
    }

    /** Replaces the review. A review needs a rating or some text: with neither it is deleted. */
    suspend fun saveReview(
        workId: Long,
        halfStars: Int?,
        body: String,
    ): Unit = writer.together { storeReview(workId, halfStars, body) }

    private suspend fun storeReview(
        workId: Long,
        halfStars: Int?,
        body: String,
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
            ReviewEntity(serverId, workId, halfStars, body, true, current?.createdAt ?: now, now, deleted = false),
        )
        writer.queue(
            OutboxKinds.REVIEW_PUT,
            ReviewPutOp.serializer(),
            ReviewPutOp(workId, body, halfStars?.toLong()),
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
    ): Unit = reportingFinished(workId) { changingReads { setStatusLocked(workId, status, today) } }

    /** One change of the reads at a time, each stored with what tells the server or not at all. */
    private suspend fun <T> changingReads(change: suspend () -> T): T = readLock.withLock { writer.together(change = change) }

    /** Runs [change] and tells [onFinishedChanged] when it made the work finished, or no longer so. */
    private suspend fun <T> reportingFinished(
        workId: Long,
        change: suspend () -> T,
    ): T {
        val before = personal.readsOf(serverId, workId)
        val result = change()
        val after = personal.readsOf(serverId, workId)
        // A second finished read of a finished book is a new "finished" too.
        val gained = after.count { it.status == "finished" } > before.count { it.status == "finished" }
        when {
            gained && after.saysFinished() -> onFinishedChanged(workId, true)
            before.saysFinished() && !after.saysFinished() -> onFinishedChanged(workId, false)
        }
        return result
    }

    private suspend fun setStatusLocked(
        workId: Long,
        status: ReadStatus,
        today: String,
    ) {
        if (status == ReadStatus.Unknown) return
        val now = clock()
        val reads = personal.readsOf(serverId, workId).newestFirst()
        val open = reads.firstOrNull { it.status == "want" || it.status == "reading" }
        if (open != null) {
            if (open.status == status.wire) return
            val startedOn = open.startedOn ?: today.takeIf { status == ReadStatus.Reading || status == ReadStatus.Finished }
            val ended = status == ReadStatus.Finished || status == ReadStatus.Abandoned
            val finishedOn = today.takeIf { ended }
            val fields = mutableMapOf<String, kotlinx.serialization.json.JsonElement>("status" to JsonPrimitive(status.wire))
            if (status == ReadStatus.Reading && open.startedOn == null) fields["started_on"] = JsonPrimitive(today)
            if (ended) fields["finished_on"] = JsonPrimitive(today)
            personal.upsertRead(
                open.copy(
                    status = status.wire,
                    startedOn = if (status == ReadStatus.Want) null else startedOn,
                    finishedOn = finishedOn,
                    updatedAt = now,
                    datePrecision = null,
                ),
            )
            writer.queue(OutboxKinds.READ_UPDATE, ReadUpdateOp.serializer(), ReadUpdateOp(open.id, JsonObject(fields)))
        } else {
            // Choosing "Finished" twice on one day must not count the book twice.
            val latest = reads.firstOrNull()
            if (latest?.status == status.wire && latest.finishedOn == today) return
            val startedOn = today.takeIf { status == ReadStatus.Reading }
            val finishedOn = today.takeIf { status == ReadStatus.Finished || status == ReadStatus.Abandoned }
            create(workId, ReadDraft(status, startedOn, finishedOn))
        }
    }

    private suspend fun create(
        workId: Long,
        draft: ReadDraft,
    ) {
        val now = clock()
        val id = minOf(-1L, (personal.minReadId(serverId) ?: 0L) - 1)
        personal.upsertRead(
            ReadEntity(
                serverId,
                id,
                workId,
                draft.status.wire,
                draft.startedOn,
                draft.finishedOn,
                draft.formatHint?.wire,
                now,
                now,
                deleted = false,
            ),
        )
        writer.queue(
            OutboxKinds.READ_CREATE,
            ReadCreateOp.serializer(),
            ReadCreateOp(id, workId, draft.status, draft.startedOn, draft.finishedOn, draft.formatHint),
        )
    }

    /** A past read typed in the history. Returns false for a second open read, which the server refuses. */
    suspend fun addRead(
        workId: Long,
        draft: ReadDraft,
    ): Boolean =
        reportingFinished(workId) {
            changingReads {
                val refused = draft.isOpen && personal.readsOf(serverId, workId).any { it.isOpen }
                if (!refused) create(workId, draft)
                !refused
            }
        }

    /**
     * "I read this before" (ADR 0023): a finished read of [month] of [year], or of unknown date when both are null,
     * and the review with it. The server makes both in one request (`journal-review`).
     */
    suspend fun addPastRead(
        workId: Long,
        halfStars: Int?,
        body: String,
        year: Int?,
        month: Int?,
    ): Long {
        require(halfStars != null || body.isNotBlank()) { "a review needs a rating or some text" }
        require((year == null) == (month == null)) { "a year and a month go together" }
        return changingReads {
            val now = clock()
            val id = minOf(-1L, (personal.minReadId(serverId) ?: 0L) - 1)
            val finishedOn = if (year != null && month != null) "%04d-%02d-01".format(java.util.Locale.ROOT, year, month) else null
            personal.upsertRead(
                ReadEntity(
                    serverId,
                    id,
                    workId,
                    ReadStatus.Finished.wire,
                    null,
                    finishedOn,
                    null,
                    now,
                    now,
                    deleted = false,
                    datePrecision = if (finishedOn == null) "unknown" else "month",
                ),
            )
            val current = personal.review(serverId, workId)
            personal.upsertReview(
                ReviewEntity(serverId, workId, halfStars, body, true, current?.createdAt ?: now, now, deleted = false),
            )
            writer.queue(
                OutboxKinds.JOURNAL_REVIEW,
                JournalReviewOp.serializer(),
                JournalReviewOp(id, workId, body, halfStars?.toLong(), year?.toLong(), month?.toLong()),
            )
            id
        }
    }

    /**
     * The dates set on a Journal card: those of the read [readId], which keeps its status; or, for a review without a
     * read, of the finished read this makes of it ("I read this before").
     */
    suspend fun setReadDates(
        workId: Long,
        readId: Long?,
        form: FinishForm,
    ) {
        if (readId != null) {
            reportingFinished(workId) { writeDates(readId, form) }
            return
        }
        val review = personal.review(serverId, workId)?.takeIf { !it.deleted } ?: return
        val month = form.finishedOn?.let(YearMonth::from)
        val made = addPastRead(workId, review.ratingHalfStars, review.body, month?.year, month?.monthValue)
        // What "I read this before" does not take: a day, and a start.
        if (form.mode == FinishMode.Day || (form.mode == FinishMode.Month && form.started != null)) writeDates(made, form)
    }

    private suspend fun writeDates(
        readId: Long,
        form: FinishForm,
    ): Unit = changingReads { personal.read(serverId, readId)?.let { writeDates(it, form) } }

    private suspend fun writeDates(
        row: ReadEntity,
        form: FinishForm,
    ) {
        val finishedOn = form.finishedOn?.toString()
        val startedOn = form.started?.toString().takeIf { form.mode != FinishMode.Unknown }
        val precision = form.mode.name.lowercase(java.util.Locale.ROOT)
        personal.upsertRead(
            row.copy(
                startedOn = startedOn,
                finishedOn = finishedOn,
                updatedAt = clock(),
                datePrecision = precision.takeIf { form.mode != FinishMode.Day },
            ),
        )
        val fields = mutableMapOf<String, JsonElement>("status" to JsonPrimitive(row.status), "date_precision" to JsonPrimitive(precision))
        if (form.mode != FinishMode.Unknown) {
            fields["finished_on"] = finishedOn?.let(::JsonPrimitive) ?: JsonNull
            fields["started_on"] = startedOn?.let(::JsonPrimitive) ?: JsonNull
        }
        writer.queue(OutboxKinds.READ_UPDATE, ReadUpdateOp.serializer(), ReadUpdateOp(row.id, JsonObject(fields)))
    }

    /** Replaces the status, dates and format of a read. Returns false for a second open read. */
    suspend fun updateRead(
        readId: Long,
        draft: ReadDraft,
    ): Boolean {
        val workId = personal.read(serverId, readId)?.workId ?: return false
        return reportingFinished(workId) { changingReads { updateReadLocked(readId, draft) } }
    }

    private suspend fun updateReadLocked(
        readId: Long,
        draft: ReadDraft,
    ): Boolean {
        val row = personal.read(serverId, readId) ?: return false
        if (draft.isOpen && personal.readsOf(serverId, row.workId).any { it.id != readId && it.isOpen }) return false
        personal.upsertRead(
            row.copy(
                status = draft.status.wire,
                startedOn = draft.startedOn,
                finishedOn = draft.finishedOn,
                formatHint = draft.formatHint?.wire,
                updatedAt = clock(),
                // A status or date typed here is exact (the server says the same).
                datePrecision =
                    row.datePrecision.takeIf { row.status == draft.status.wire && row.finishedOn == draft.finishedOn },
            ),
        )

        fun text(value: String?) = value?.let(::JsonPrimitive) ?: JsonNull
        val fields =
            JsonObject(
                mapOf(
                    "status" to JsonPrimitive(draft.status.wire),
                    "started_on" to text(draft.startedOn),
                    "finished_on" to text(draft.finishedOn),
                    "format_hint" to text(draft.formatHint?.wire),
                ),
            )
        writer.queue(OutboxKinds.READ_UPDATE, ReadUpdateOp.serializer(), ReadUpdateOp(readId, fields))
        return true
    }

    private val ReadDraft.isOpen get() = status == ReadStatus.Want || status == ReadStatus.Reading

    private val ReadEntity.isOpen get() = status == "want" || status == "reading"

    suspend fun deleteRead(readId: Long) {
        val workId = personal.read(serverId, readId)?.workId ?: return
        reportingFinished(workId) {
            changingReads {
                personal.read(serverId, readId)?.let { row ->
                    personal.upsertRead(row.copy(deleted = true, updatedAt = clock()))
                    writer.queue(OutboxKinds.READ_DELETE, ReadDeleteOp.serializer(), ReadDeleteOp(readId))
                }
            }
        }
    }

    /** Clears a date of a read (a `null` in the PATCH). */
    suspend fun clearFinishedOn(readId: Long): Unit =
        changingReads {
            personal.read(serverId, readId)?.let { row ->
                personal.upsertRead(row.copy(finishedOn = null, updatedAt = clock(), datePrecision = null))
                writer.queue(
                    OutboxKinds.READ_UPDATE,
                    ReadUpdateOp.serializer(),
                    ReadUpdateOp(readId, JsonObject(mapOf("finished_on" to JsonNull))),
                )
            }
        }
}

internal fun List<ReadStatus>.byWire(wire: String): ReadStatus = firstOrNull { it.wire == wire } ?: ReadStatus.Unknown

/** The server's order: by the finish, else start, else creation date; a read not sent yet counts as newer. */
internal fun List<ReadEntity>.newestFirst(): List<ReadEntity> =
    sortedWith(
        compareByDescending<ReadEntity> {
            // A read of unknown date counts as the oldest.
            if (it.datePrecision == "unknown") {
                ""
            } else {
                it.finishedOn ?: it.startedOn ?: LocalDate.ofEpochDay(it.createdAt / 86_400).toString()
            }
        }.thenByDescending { if (it.id < 0) Long.MAX_VALUE / 2 - it.id else it.id },
    )

/**
 * Whether the reads of one work say the user is done with it: the newest read is "finished" and nothing is open
 * (somebody reading it again has not finished it).
 */
internal fun List<ReadEntity>.saysFinished(): Boolean =
    none { it.status == "want" || it.status == "reading" } && newestFirst().firstOrNull()?.status == "finished"
