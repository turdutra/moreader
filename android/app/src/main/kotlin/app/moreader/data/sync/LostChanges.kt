package app.moreader.data.sync

import androidx.room.withTransaction
import app.moreader.audio.ListeningOutbox
import app.moreader.audio.ListeningPayload
import app.moreader.data.api.ApiException
import app.moreader.data.api.ApiJson
import app.moreader.data.api.BadResponseException
import app.moreader.data.api.MoreaderApi
import app.moreader.data.api.ProgressInfoDto
import app.moreader.data.api.RestoredInfoDto
import app.moreader.data.api.WorkSummaryDto
import app.moreader.data.db.AnnotationEntity
import app.moreader.data.db.ClippingEntity
import app.moreader.data.db.CollectionEntity
import app.moreader.data.db.CollectionWorkEntity
import app.moreader.data.db.HiddenWorkEntity
import app.moreader.data.db.JournalCacheEntity
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.db.ProgressEntity
import app.moreader.data.db.ReadEntity
import app.moreader.data.db.ReviewEntity
import app.moreader.data.model.ReadFormat
import app.moreader.data.model.ReadStatus
import app.moreader.data.outbox.GivenUp
import app.moreader.data.outbox.OutboxGroup
import app.moreader.data.reading.ReadingOutbox
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.longOrNull
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.util.Base64
import java.util.zip.GZIPInputStream
import java.util.zip.GZIPOutputStream

/** What the user is asked after the server was restored from an older copy. */
data class LostQuestion(
    val id: Long,
    /** The server has all that was stored up to this time (unix seconds). */
    val until: Long,
    /** What only this phone has, by kind. */
    val counts: Map<OutboxGroup, Int>,
    /** How many of them are about books the server has not found again. */
    val waitForBooks: Int,
)

/**
 * What this phone has and a server that was restored from an older copy has not (ADR 0038): what was written after that
 * copy was made, here or on another device, and reached this phone.
 *
 * The sync that hears of the restore sets the rows of the mirrors aside ([setAside]), takes over what the server has, and
 * keeps those of them that the server lacks ([compare]), all in one transaction. What this phone had not sent yet goes out
 * by itself; the rest once the user says so ([answer]). They go through the outbox like any other change ([deliver]), and
 * by the usual rule: a later change on the server stays.
 *
 * An id after the copy's last one can be another book's now. The rows of such books wait until the server has the book
 * again: the one with a later id, too, that has the same title, credits and number.
 */
class LostChanges(
    private val api: MoreaderApi,
    private val db: MoreaderDatabase,
    private val writer: SyncWriter,
    /** Told of what waited for its book in vain. */
    private val givenUp: GivenUp = GivenUp(db.journal()),
    private val clock: () -> Long = System::currentTimeMillis,
) {
    private val serverId = writer.serverId
    private val userId = writer.userId
    private val personal = db.personal()
    private val journal = db.journal()
    private val rule = PositionRule(api, journal, serverId)

    /** One delivery at a time: each asks the server between two looks at what is kept. */
    private val delivery = Mutex()

    // ---- the question ----

    fun observe(): Flow<LostQuestion?> =
        journal
            .observeCache(serverId, KEY)
            .map { row ->
                parse(row?.json).firstOrNull { !it.answered && it.asked.size > 0 }?.let {
                    LostQuestion(it.id, it.knownUntil, it.asked.counts(), it.asked.select { change -> !it.hasBook(change) }.size)
                }
            }.distinctUntilChanged()

    /** [send]: what the question [id] is about goes to the server. Otherwise it is forgotten: this phone shows the server's. */
    suspend fun answer(
        id: Long,
        send: Boolean,
    ) {
        change(id) { if (send) it.copy(answered = true) else it.copy(asked = LostRows()) }
        deliver()
    }

    // ---- hearing of a restore ----

    /** The rows as they were, and which of them this phone had not sent. */
    internal class Aside(
        val history: LostHistory,
        val unsent: Set<String>,
        /** Of restores before this one, what still waits. */
        val earlier: List<LostHistory>,
        /** The items whose place stays in the outbox. */
        val places: Set<Long>,
    )

    /**
     * Takes what may be lost out of the mirrors and the outbox, in the transaction that wipes them. The position and marks
     * of the items in [kept] are left out: a book of the phone has them.
     */
    internal suspend fun setAside(
        known: RestoredInfoDto,
        kept: Set<Long>,
    ): Aside {
        val unsent = HashSet<String>()
        val listening = mutableListOf<ListeningPayload>()
        val stay = HashSet<Long>()
        for (row in db.outbox().all(serverId, userId)) {
            if (row.kind == ListeningOutbox.KIND || row.kind == ReadingOutbox.KIND) {
                val chunk = runCatching { ApiJson.decodeFromString(ListeningPayload.serializer(), row.payloadJson) }.getOrNull()
                if (chunk == null || chunk.itemId <= known.knownItem) continue
                listening += chunk
            } else if (row.kind == OutboxKinds.WORD_CREATE) {
                // It stays and goes out. An item id the restored server does not know may be another book's by now:
                // the word is sent without its book.
                val word = runCatching { ApiJson.decodeFromString(WordCreateOp.serializer(), row.payloadJson) }.getOrNull()
                if (word?.itemId != null && word.itemId > known.knownItem) {
                    val bare = ApiJson.encodeToString(WordCreateOp.serializer(), word.copy(itemId = null, locator = null))
                    db.outbox().updatePayload(row.id, bare)
                }
                continue
            } else if (row.kind == OutboxKinds.PROGRESS_PUT) {
                // It may wait for the user, who was asked about another device's place: that goes on.
                val item = row.dedupeKey?.removePrefix("progress:")?.toLongOrNull() ?: continue
                if (item <= known.knownItem) {
                    stay += item
                    continue
                }
                unsent += "place:$item"
            } else {
                // The mirrors have the outcome of these: it is compared with what the server has, and told as a whole.
                unsent += keysOf(row.kind, row.payloadJson) ?: continue
            }
            db.outbox().delete(row.id)
        }

        fun late(
            time: Long,
            key: String,
        ) = time > known.knownUntil || key in unsent
        val rows =
            LostRows(
                reviews = journal.reviewsWithRemoved(serverId).filter { late(it.updatedAt, it.key) },
                reads = personal.allReadsWithRemoved(serverId).filter { late(it.updatedAt, it.key) },
                folders = personal.allCollections(serverId).filter { late(it.updatedAt, it.key) },
                members = personal.allCollectionWorks(serverId).filter { late(it.updatedAt, it.key) },
                hidden = personal.hiddenRows(serverId).filter { late(it.updatedAt, it.key) },
                marks = personal.allMarks(serverId).filter { late(it.updatedAt, it.key) && it.itemId !in kept },
                clippings = journal.allClippings(serverId).filter { late(it.updatedAt, it.key) },
                places = personal.allProgress(serverId).filter { late(it.changedAt, it.key) && it.itemId !in kept && it.itemId !in stay },
                listening = listening,
            )
        val comics =
            db
                .phone()
                .all()
                .filter { it.originItemId in kept && it.fingerprints.isEmpty() }
                .mapTo(HashSet()) { it.originItemId }
        // Fewer ids are known than after an earlier restore, and none of the books found since.
        val earlier =
            load().map { h ->
                val before = h.books.map { it.copy(found = null, items = it.items.map { item -> item.copy(found = null) }) }
                val more = describe(h.asked + h.unsent, h.comics, known).filter { new -> before.none { it.work == new.work } }
                h.copy(
                    knownItem = minOf(h.knownItem, known.knownItem),
                    knownWork = minOf(h.knownWork, known.knownWork),
                    books = before + more,
                )
            }
        val history =
            LostHistory(
                id = maxOf(clock(), (earlier.maxOfOrNull { it.id } ?: 0) + 1),
                knownUntil = known.knownUntil,
                knownItem = known.knownItem,
                knownWork = known.knownWork,
                asked = rows,
                comics = comics,
                books = describe(rows, comics, known),
            )
        return Aside(history, unsent, earlier, stay)
    }

    /**
     * Keeps those of the rows in [aside] that the server, whose rows are in the mirrors now, does not have. [places]: all of
     * the server's, also where the mirror has one of this phone that still waits.
     */
    internal suspend fun compare(
        aside: Aside,
        places: List<ProgressInfoDto>,
    ) {
        val all = aside.history
        val gone = all.asked.folders.filter { !it.deleted && sameFolder(it) == null }
        val here = all.copy(lostFolders = gone.mapTo(HashSet()) { it.id })
        val missing = here.asked.select { here.lacks(it) }
        val history =
            here.copy(
                asked = missing.select { it.key !in aside.unsent && it !is ListeningPayload },
                unsent = missing.select { it.key in aside.unsent || it is ListeningPayload },
            )
        store(aside.earlier + history)
        db.phone().loseOrigins(serverId, userId, all.knownItem)
        for (item in aside.places) {
            // Older than what reading here started from: the server went back, nobody moved it.
            val base = rule.base(item) ?: continue
            val there = places.firstOrNull { it.itemId == item }
            if (there == null || there.updatedAt < base.updatedAt) rule.setBase(item, there)
        }
    }

    // ---- sending ----

    /** The server gave a folder made here its id: what waits for a book of that folder follows. Runs in its transaction. */
    suspend fun onFolderCreated(
        temporary: Long,
        real: Long,
    ) {
        val all = load()
        if (all.none { temporary in it.folders.values }) return
        store(all.map { h -> h.copy(folders = h.folders.mapValues { (_, id) -> if (id == temporary) real else id }) })
    }

    /**
     * Queues what may go and has its book on the server; the rest waits for the next sync. Quiet when the server is not
     * there: only looking for books needs it.
     */
    suspend fun deliver() =
        delivery.withLock {
            for (history in load()) {
                val books = lookUp(history)
                writer.together(wake = false) { change(history.id) { queue(it.copy(books = books)) } }
            }
            writer.wake()
        }

    /** [history] without what was queued. */
    private suspend fun queue(history: LostHistory): LostHistory {
        var h = if (history.answered) history.copy(unsent = history.unsent + history.asked, asked = LostRows()) else history
        // What is in a folder that was left out is left out with it.
        val members = h.unsent.members.filter { h.folder(it.collectionId) != null || h.awaitsFolder(it.collectionId) }
        val (made, foldersLeft) = queueFolders(h)
        h = made
        val rest = h.unsent.copy(folders = emptyList(), members = members)
        val ready = rest.select { h.canGo(it) }
        val waiting = rest.select { !h.canGo(it) }
        queueMembers(h, ready.members)
        for (r in ready.reviews) if (h.lacks(r)) queueReview(r, h.work(r.workId) ?: continue)
        for (r in ready.reads) if (h.lacks(r)) queueRead(r, h.work(r.workId) ?: continue)
        queueHidden(h, ready.hidden)
        for (r in ready.marks) if (h.lacks(r)) queueMark(r, h.item(r.itemId))
        for (r in ready.clippings) if (h.lacks(r)) queueClipping(r, h)
        for (r in ready.places) if (h.lacks(r)) queuePlace(r, h.item(r.itemId) ?: continue)
        for (r in ready.listening) {
            val chunk = r.copy(itemId = h.item(r.itemId) ?: continue)
            val kind = if (chunk.reading) ReadingOutbox.KIND else ListeningOutbox.KIND
            writer.queue(kind, ListeningPayload.serializer(), chunk, wake = false)
        }
        for (comic in h.comics) h.item(comic)?.let { db.phone().foundOrigin(serverId, userId, -comic, it) }
        return giveUpLate(
            h.copy(
                unsent = waiting.copy(folders = foldersLeft),
                comics = h.comics.filterTo(HashSet()) { h.item(it) == null },
            ),
        )
    }

    /** A book that did not come back in a month will not: what waits for it is told as not saved, like any other change. */
    private suspend fun giveUpLate(history: LostHistory): LostHistory {
        if (clock() - history.id < WAIT_MS) return history
        for ((group, count) in history.unsent.counts()) repeat(count) { givenUp.add(serverId, KIND_OF.getValue(group)) }
        return history.copy(unsent = LostRows(), comics = emptySet())
    }

    /** Parents before what is in them. */
    private suspend fun queueFolders(history: LostHistory): Pair<LostHistory, List<CollectionEntity>> {
        var h = history
        var left = h.unsent.folders.filter { h.lacks(it) }
        while (left.isNotEmpty()) {
            val (ready, blocked) = left.partition { r ->
                r.deleted || r.parentId?.let { h.folder(it) == null && h.awaitsFolder(it) } != true
            }
            if (ready.isEmpty()) break
            for (r in ready) h = queueFolder(h, r)
            left = blocked
        }
        return h to left
    }

    private suspend fun queueFolder(
        h: LostHistory,
        r: CollectionEntity,
    ): LostHistory {
        val there = sameFolder(r)
        if (r.deleted) {
            personal.upsertCollection((there ?: return h).copy(deleted = true, updatedAt = r.updatedAt))
            // What was inside is deleted by a row of its own, or was not.
            writer.queue(
                OutboxKinds.COLLECTION_DELETE,
                CollectionIdOp.serializer(),
                CollectionIdOp(there.id, keepInside = true),
                wake = false,
            )
            return h
        }
        // The folder it was in may be gone from the server, or left out: then it is at the top.
        val parent = r.parentId?.let { h.folder(it) }?.takeIf { personal.collection(serverId, it)?.deleted == false }
        if (there != null) {
            personal.upsertCollection(r.copy(parentId = parent, coverWorkId = there.coverWorkId))
            val fields = mutableMapOf<String, JsonElement>()
            if (r.name != there.name) fields["name"] = JsonPrimitive(r.name)
            if (r.description != there.description) fields["description"] = JsonPrimitive(r.description)
            if (r.ordered != there.ordered) fields["ordered"] = JsonPrimitive(r.ordered)
            if (r.visibility != there.visibility) fields["visibility"] = JsonPrimitive(r.visibility)
            if (r.filterJson != there.filterJson) locatorOf(r.filterJson)?.let { fields["filter"] = it }
            if (fields.isNotEmpty()) {
                val op = CollectionUpdateOp(there.id, JsonObject(fields))
                writer.queue(OutboxKinds.COLLECTION_UPDATE, CollectionUpdateOp.serializer(), op, wake = false)
            }
            if (parent != there.parentId) {
                writer.queue(OutboxKinds.COLLECTION_MOVE, CollectionMoveOp.serializer(), CollectionMoveOp(there.id, parent), wake = false)
            }
            return h
        }
        // Another phone may have sent it back already.
        val twin = personal.collections(serverId).firstOrNull { it.name == r.name && it.kind == r.kind && it.parentId == parent }
        if (twin != null) return h.copy(folders = h.folders + (r.id to twin.id))
        val id = minOf(-1L, (personal.minCollectionId(serverId) ?: 0L) - 1)
        personal.upsertCollection(r.copy(id = id, parentId = parent, coverWorkId = null))
        writer.queue(
            OutboxKinds.COLLECTION_CREATE,
            CollectionCreateOp.serializer(),
            CollectionCreateOp(id, r.name, r.description, r.kind, r.ordered, r.visibility, parent, locatorOf(r.filterJson)),
            wake = false,
        )
        return h.copy(folders = h.folders + (r.id to id))
    }

    private suspend fun queueMembers(
        h: LostHistory,
        rows: List<CollectionWorkEntity>,
    ) {
        for ((folder, members) in rows.filter { h.lacks(it) }.groupBy { h.folder(it.collectionId) }) {
            if (folder == null) continue
            val here = members.mapNotNull { r -> h.work(r.workId)?.let { r.copy(collectionId = folder, workId = it) } }
            val present = personal.collectionWorks(serverId, folder).mapTo(HashSet()) { it.workId }
            personal.upsertCollectionWorkRows(here)
            val added = here.filter { !it.deleted && it.workId !in present }.sortedBy { it.position }.map { it.workId }
            for (part in added.chunked(OutboxKinds.BATCH_SIZE)) {
                val op = CollectionWorksOp(folder, part)
                writer.queue(OutboxKinds.COLLECTION_WORKS_ADD, CollectionWorksOp.serializer(), op, wake = false)
            }
            for (r in here.filter { it.deleted }) {
                val op = CollectionWorkRemoveOp(folder, r.workId)
                writer.queue(OutboxKinds.COLLECTION_WORKS_REMOVE, CollectionWorkRemoveOp.serializer(), op, wake = false)
            }
            if (personal.collection(serverId, folder)?.ordered == true) {
                val order = personal.collectionWorks(serverId, folder).sortedWith(compareBy({ it.position }, { it.addedAt }))
                val op = CollectionWorksOp(folder, order.map { it.workId })
                writer.queue(OutboxKinds.COLLECTION_ORDER, CollectionWorksOp.serializer(), op, dedupeKey = "order:$folder", wake = false)
            }
        }
    }

    private suspend fun queueReview(
        r: ReviewEntity,
        work: Long,
    ) {
        personal.upsertReview(r.copy(workId = work))
        if (r.deleted) {
            writer.queue(OutboxKinds.REVIEW_DELETE, WorkOp.serializer(), WorkOp(work), dedupeKey = "review:$work", wake = false)
        } else {
            val op = ReviewPutOp(work, r.body, r.ratingHalfStars?.toLong())
            writer.queue(OutboxKinds.REVIEW_PUT, ReviewPutOp.serializer(), op, dedupeKey = "review:$work", wake = false)
        }
    }

    private suspend fun queueRead(
        r: ReadEntity,
        work: Long,
    ) {
        val there = sameRead(r)
        if (r.deleted) {
            personal.upsertRead((there ?: return).copy(deleted = true, updatedAt = r.updatedAt))
            writer.queue(OutboxKinds.READ_DELETE, ReadDeleteOp.serializer(), ReadDeleteOp(there.id), wake = false)
            return
        }
        val id = there?.id ?: minOf(-1L, (personal.minReadId(serverId) ?: 0L) - 1)
        personal.upsertRead(r.copy(id = id, workId = there?.workId ?: work))
        if (there == null) {
            val format = ReadFormat.entries.firstOrNull { it.wire == r.formatHint }
            val op = ReadCreateOp(id, work, ReadStatus.entries.byWire(r.status), r.startedOn, r.finishedOn, format)
            writer.queue(OutboxKinds.READ_CREATE, ReadCreateOp.serializer(), op, wake = false)
            // A new read has exact days; how much is known of an inexact one is said after it.
            if (r.datePrecision == null) return
        }
        val fields = mutableMapOf<String, JsonElement>("status" to JsonPrimitive(r.status))
        if (r.status == ReadStatus.Finished.wire) fields["date_precision"] = JsonPrimitive(r.datePrecision ?: "day")
        if (r.datePrecision != "unknown") {
            fields["started_on"] = JsonPrimitive(r.startedOn)
            fields["finished_on"] = JsonPrimitive(r.finishedOn)
        }
        fields["format_hint"] = JsonPrimitive(r.formatHint)
        writer.queue(OutboxKinds.READ_UPDATE, ReadUpdateOp.serializer(), ReadUpdateOp(id, JsonObject(fields)), wake = false)
    }

    private suspend fun queueHidden(
        h: LostHistory,
        rows: List<HiddenWorkEntity>,
    ) {
        val here = rows.filter { h.lacks(it) }.mapNotNull { r -> h.work(r.workId)?.let { r.copy(workId = it) } }
        personal.upsertHiddenRows(here)
        for ((shown, rowsOfKind) in here.groupBy { it.deleted }) {
            val kind = if (shown) OutboxKinds.HIDDEN_REMOVE_BATCH else OutboxKinds.HIDDEN_ADD_BATCH
            for (part in rowsOfKind.map { it.workId }.chunked(OutboxKinds.BATCH_SIZE)) {
                writer.queue(kind, WorksOp.serializer(), WorksOp(part), wake = false)
            }
        }
    }

    private suspend fun queueMark(
        r: AnnotationEntity,
        item: Long?,
    ) {
        val there = personal.annotation(serverId, r.id)
        when {
            r.deleted -> {
                personal.upsertAnnotation((there ?: return).copy(deleted = true, updatedAt = r.updatedAt))
                writer.queueMarkRemoval(there)
            }

            there != null -> {
                val changed = there.copy(note = r.note, color = r.color, updatedAt = r.updatedAt)
                personal.upsertAnnotation(changed)
                writer.queueMarkText(changed)
            }

            item != null -> {
                val locator = locatorIn(r.locatorJson, moved = item != r.itemId) ?: return
                val mark = r.copy(itemId = item, locatorJson = locator.toString())
                personal.upsertAnnotation(mark)
                writer.queueNewMark(mark, locator)
            }
        }
    }

    private suspend fun queueClipping(
        r: ClippingEntity,
        h: LostHistory,
    ) {
        val there = journal.clipping(serverId, r.id)
        when {
            r.deleted -> {
                journal.upsertClipping((there ?: return).copy(deleted = true, updatedAt = r.updatedAt))
                writer.queueClippingRemoval(there)
            }

            there != null -> {
                val changed = there.copy(note = r.note, updatedAt = r.updatedAt)
                journal.upsertClipping(changed)
                writer.queueClippingNote(changed)
            }

            else -> {
                val item = r.itemId?.let { h.item(it) } ?: return
                val locator = locatorIn(r.locatorJson, moved = item != r.itemId)
                val clipping = r.copy(itemId = item, workId = h.work(r.workId) ?: return, locatorJson = locator?.toString())
                journal.upsertClipping(clipping)
                writer.queueNewClipping(clipping)
            }
        }
    }

    private suspend fun queuePlace(
        r: ProgressEntity,
        item: Long,
    ) {
        // The server's place was made before this one: it is what reading here went on from, not another device's news.
        rule.setBase(item, personal.progress(serverId, item)?.toDto())
        val locator = locatorIn(r.locatorJson, moved = item != r.itemId) ?: return
        personal.upsertProgress(r.copy(itemId = item, locatorJson = locator.toString(), changedAt = 0, deviceId = null))
        val op = ProgressPutOp(item, locator, r.percent, r.updatedAt, r.positionS)
        writer.queue(OutboxKinds.PROGRESS_PUT, ProgressPutOp.serializer(), op, dedupeKey = "progress:$item", wake = false)
    }

    /** [moved]: the item has another id now, and so have its files; `position_s` counts from the start of the book. */
    private fun locatorIn(
        json: String?,
        moved: Boolean,
    ): JsonObject? = locatorOf(json)?.let { if (moved) JsonObject(it - "file_id") else it }

    // ---- what the server lacks: its rows are in the mirrors ----

    private suspend fun LostHistory.lacks(row: Any): Boolean =
        when (row) {
            is ReviewEntity -> lacksReview(row)
            is ReadEntity -> lacksRead(row)
            is CollectionEntity -> lacksFolder(row)
            is CollectionWorkEntity -> lacksMember(row)
            is HiddenWorkEntity -> lacksHidden(row)
            is AnnotationEntity -> lacksMark(row)
            is ClippingEntity -> lacksClipping(row)
            is ProgressEntity -> lacksPlace(row)
            else -> true
        }

    private suspend fun LostHistory.lacksReview(r: ReviewEntity): Boolean {
        val there = personal.review(serverId, work(r.workId) ?: return !r.deleted)
        if (there != null && there.updatedAt > r.updatedAt) return false
        val alive = there?.takeIf { !it.deleted }
        return if (r.deleted) alive != null else alive?.body != r.body || alive.ratingHalfStars != r.ratingHalfStars
    }

    private suspend fun LostHistory.lacksHidden(r: HiddenWorkEntity): Boolean {
        val there = personal.hidden(serverId, work(r.workId) ?: return !r.deleted)
        if (there != null && there.updatedAt > r.updatedAt) return false
        return (there?.deleted == false) == r.deleted
    }

    /** The server's row of the same read. Its number alone does not say so: it may have been given again. */
    private suspend fun sameRead(r: ReadEntity): ReadEntity? =
        personal.read(serverId, r.id)?.takeIf { r.id > 0 && it.createdAt == r.createdAt && !it.deleted }

    private suspend fun LostHistory.lacksRead(r: ReadEntity): Boolean {
        val there = sameRead(r)
        if (there != null) {
            if (there.updatedAt > r.updatedAt) return false
            return r.deleted || there.copy(updatedAt = r.updatedAt, workId = r.workId) != r
        }
        if (r.deleted || personal.read(serverId, r.id)?.let { it.createdAt == r.createdAt } == true) return false
        val others = personal.readsOf(serverId, work(r.workId) ?: return true)
        if (r.isOpen && others.any { it.isOpen }) return false
        return others.none { it.status == r.status && it.startedOn == r.startedOn && it.finishedOn == r.finishedOn }
    }

    private val ReadEntity.isOpen get() = status == ReadStatus.Want.wire || status == ReadStatus.Reading.wire

    private suspend fun sameFolder(r: CollectionEntity): CollectionEntity? =
        personal.collection(serverId, r.id)?.takeIf { r.id > 0 && it.createdAt == r.createdAt && !it.deleted }

    private suspend fun LostHistory.lacksFolder(r: CollectionEntity): Boolean {
        val there = sameFolder(r)
        if (there != null) {
            if (there.updatedAt > r.updatedAt) return false
            return r.deleted || r.name != there.name || r.description != there.description || r.ordered != there.ordered ||
                r.visibility != there.visibility || r.filterJson != there.filterJson ||
                r.parentId?.let { folder(it) ?: it } != there.parentId
        }
        return !r.deleted && r.id !in folders && r.id in lostFolders
    }

    private suspend fun LostHistory.lacksMember(r: CollectionWorkEntity): Boolean {
        val folder = folder(r.collectionId) ?: return !r.deleted
        val there = personal.collectionWork(serverId, folder, work(r.workId) ?: return !r.deleted)
        if (there != null && there.updatedAt > r.updatedAt) return false
        val alive = there?.deleted == false
        if (r.deleted || !alive) return alive == r.deleted
        return there.position != r.position && personal.collection(serverId, folder)?.ordered == true
    }

    private suspend fun lacksMark(r: AnnotationEntity): Boolean {
        val there = personal.annotation(serverId, r.id) ?: return !r.deleted
        if (there.deleted || there.updatedAt > r.updatedAt) return false
        return r.deleted || there.note != r.note || there.color != r.color
    }

    private suspend fun lacksClipping(r: ClippingEntity): Boolean {
        // One whose file was purged is a text without a book: there is nothing to make it from.
        val there = journal.clipping(serverId, r.id) ?: return !r.deleted && r.itemId != null
        if (there.deleted || there.updatedAt > r.updatedAt) return false
        return r.deleted || there.note != r.note
    }

    private suspend fun LostHistory.lacksPlace(r: ProgressEntity): Boolean {
        val there = personal.progress(serverId, item(r.itemId) ?: return true) ?: return true
        return there.updatedAt < r.updatedAt && there.locatorJson != r.locatorJson
    }

    // ---- which book it is now ----

    /** What the phone knows of the books in [rows] whose ids the server may have given to others. */
    private suspend fun describe(
        rows: LostRows,
        comics: Set<Long>,
        known: RestoredInfoDto,
    ): List<LostBook> {
        val works = HashMap<Long, MutableSet<Long>>()

        fun add(
            work: Long,
            item: Long? = null,
        ) {
            val unknown = item?.takeIf { it > known.knownItem }
            if (work > known.knownWork || unknown != null) works.getOrPut(work) { mutableSetOf() } += listOfNotNull(unknown)
        }
        rows.reviews.forEach { add(it.workId) }
        rows.reads.forEach { add(it.workId) }
        rows.members.forEach { add(it.workId) }
        rows.hidden.forEach { add(it.workId) }
        rows.clippings.forEach { add(it.workId, it.itemId) }
        for (item in rows.marks.map { it.itemId } + rows.places.map { it.itemId } + rows.listening.map { it.itemId } + comics) {
            if (item <= known.knownItem) continue
            val work =
                db.library().item(serverId, item)?.workId ?: db.downloads().get(serverId, userId, item)?.workId
                    ?: rows.clippings.firstOrNull { it.itemId == item }?.workId
            // Nothing says which book it was: it will wait in vain, and be told of.
            if (work != null) add(work, item)
        }
        return works.map { (work, items) -> describe(work, items, known) }
    }

    private suspend fun describe(
        work: Long,
        items: Set<Long>,
        known: RestoredInfoDto,
    ): LostBook {
        val cached = db.library().work(serverId, work)
        val listed = if (cached == null) journal.journalWork(serverId, work) else null
        val stored = db.library().itemsOfWorks(serverId, listOf(work)).associateBy { it.id }
        return LostBook(
            work = work,
            title = cached?.title ?: listed?.title,
            names = (cached?.contributorsJson ?: listed?.authorsJson)?.let(::namesIn).orEmpty(),
            series = cached?.seriesName ?: listed?.seriesName,
            volume = cached?.volumeNumber ?: listed?.volumeNumber,
            chapter = cached?.chapterNumber ?: listed?.chapterNumber,
            items = items.map { id -> stored[id].let { LostItem(id, it?.kind, it?.filesCount, it?.pages) } },
            found = work.takeIf { it <= known.knownWork },
        )
    }

    /** The names in a list of credits, or in a plain list of names. */
    private fun namesIn(json: String): Set<String> =
        runCatching {
            ApiJson.parseToJsonElement(json).jsonArray.mapNotNullTo(HashSet()) {
                ((it as? JsonObject)?.get("name") ?: it as? JsonPrimitive)?.let { name -> (name as? JsonPrimitive)?.contentOrNull }
            }
        }.getOrDefault(emptySet())

    /** The books of [history], with those the server has again. */
    private suspend fun lookUp(history: LostHistory): List<LostBook> {
        val books = history.books.toMutableList()
        for ((index, book) in books.withIndex()) {
            if (book.found != null && book.items.all { it.found != null }) continue
            try {
                val work = book.found ?: search(book, history.knownWork) ?: continue
                books[index] =
                    book.copy(
                        found = work,
                        items = if (book.items.isEmpty()) book.items else findItems(book.items, work, history.knownItem),
                    )
            } catch (_: IOException) {
                break
            } catch (e: ApiException) {
                if (e.status != 404) break
            } catch (_: BadResponseException) {
                break
            }
        }
        return books
    }

    private suspend fun search(
        book: LostBook,
        known: Long,
    ): Long? {
        val title = book.title ?: return null
        val page = api.listWorks(SEARCH_LIMIT, 0, title.take(SEARCH_CHARS), includeHidden = true)
        // Two that look the same are not told apart: better none than the wrong one.
        return page.items
            .filter { it.id > known && book.isSame(it) }
            .singleOrNull()
            ?.id
    }

    private fun LostBook.isSame(work: WorkSummaryDto): Boolean {
        val credited = work.authors.mapTo(HashSet()) { it.name }
        return work.title == title && work.series?.name == series && work.volumeNumber == volume && work.chapterNumber == chapter &&
            (names == credited || (names.isNotEmpty() && credited.containsAll(names)))
    }

    private suspend fun findItems(
        items: List<LostItem>,
        work: Long,
        known: Long,
    ): List<LostItem> {
        val there = api.work(work).items.filter { it.id > known }
        return items.map { item ->
            val same =
                there.filter {
                    item.kind == null ||
                        (
                            it.kind.wire == item.kind && it.filesCount.toInt() == item.files &&
                                (item.pages == null || it.pages?.toInt() == item.pages)
                        )
                }
            item.copy(found = same.singleOrNull()?.id)
        }
    }

    // ---- keeping them: one row of the Journal's cache, which a resync leaves and a sign-out does not ----

    private suspend fun load(): List<LostHistory> = parse(journal.cache(serverId, KEY)?.json)

    private fun parse(packed: String?): List<LostHistory> {
        if (packed == null) return emptyList()
        val json = GZIPInputStream(Base64.getDecoder().decode(packed).inputStream()).use { it.readBytes().decodeToString() }
        return ApiJson.decodeFromString(ListSerializer(LostHistory.serializer()), json)
    }

    /** Packed: Android cannot read a row of more than 2 MB, and what was read and marked in a month may come near that. */
    private fun pack(all: List<LostHistory>): String {
        val bytes = ByteArrayOutputStream()
        GZIPOutputStream(bytes).use { it.write(ApiJson.encodeToString(ListSerializer(LostHistory.serializer()), all).encodeToByteArray()) }
        return Base64.getEncoder().encodeToString(bytes.toByteArray())
    }

    private suspend fun store(all: List<LostHistory>) {
        val left = all.filter { it.asked.size > 0 || it.unsent.size > 0 || it.comics.isNotEmpty() }
        if (left.isEmpty()) {
            journal.deleteCache(serverId, KEY)
        } else {
            journal.upsertCache(JournalCacheEntity(serverId, KEY, pack(left), clock()))
        }
    }

    private suspend fun change(
        id: Long,
        change: suspend (LostHistory) -> LostHistory,
    ) = db.withTransaction { store(load().map { if (it.id == id) change(it) else it }) }

    internal companion object {
        /** In `journal_cache`; [app.moreader.data.db.PersonalDao.deleteJournalCache] leaves it. */
        const val KEY = "restored"
        private const val SEARCH_LIMIT = 100

        /** What the server takes in one search. */
        private const val SEARCH_CHARS = 200

        /** How long something waits for its book. */
        const val WAIT_MS = 30L * 24 * 60 * 60 * 1000

        /** A kind of each group, for [GivenUp]. */
        private val KIND_OF =
            mapOf(
                OutboxGroup.Reviews to OutboxKinds.REVIEW_PUT,
                OutboxGroup.Folders to OutboxKinds.COLLECTION_CREATE,
                OutboxGroup.Hidden to OutboxKinds.HIDDEN_ADD,
                OutboxGroup.Marks to OutboxKinds.ANNOTATION_CREATE,
                OutboxGroup.Clippings to OutboxKinds.CLIPPING_CREATE,
                OutboxGroup.Positions to OutboxKinds.PROGRESS_PUT,
                OutboxGroup.Listening to ListeningOutbox.KIND,
            )

        /** The [key]s of the rows a waiting change is about; null for one that is about no row of the mirrors. */
        fun keysOf(
            kind: String,
            payloadJson: String,
        ): Set<String>? {
            val payload = runCatching { ApiJson.parseToJsonElement(payloadJson).jsonObject }.getOrNull() ?: return null

            fun number(name: String) = (payload[name] as? JsonPrimitive)?.longOrNull
            val works =
                listOfNotNull(number("work_id")) +
                    (payload["work_ids"] as? JsonArray).orEmpty().mapNotNull { (it as? JsonPrimitive)?.longOrNull }
            val id = (payload["id"] as? JsonPrimitive)?.contentOrNull
            val folder = number("collection_id")
            val read = number("read_id")
            return when (OutboxGroup.of(kind)) {
                OutboxGroup.Reviews -> {
                    val review = if (kind == OutboxKinds.READ_CREATE) emptyList() else works.map { "review:$it" }
                    (review + listOfNotNull(read?.let { "read:$it" })).toSet()
                }

                OutboxGroup.Folders -> {
                    works.mapTo(HashSet()) { "member:$folder:$it" } +
                        if (works.isEmpty()) setOf("folder:$folder") else emptySet()
                }

                OutboxGroup.Hidden -> {
                    works.mapTo(HashSet()) { "hidden:$it" }
                }

                OutboxGroup.Marks -> {
                    setOf("mark:$id")
                }

                OutboxGroup.Clippings -> {
                    setOf("clipping:$id")
                }

                OutboxGroup.Positions -> {
                    setOf("place:${number("item_id")}")
                }

                OutboxGroup.Listening, OutboxGroup.Settings, OutboxGroup.Other -> {
                    null
                }
            }
        }
    }
}

/** What names a row in the mirrors. */
internal val Any.key: String
    get() =
        when (this) {
            is ReviewEntity -> "review:$workId"
            is ReadEntity -> "read:$id"
            is CollectionEntity -> "folder:$id"
            is CollectionWorkEntity -> "member:$collectionId:$workId"
            is HiddenWorkEntity -> "hidden:$workId"
            is AnnotationEntity -> "mark:$id"
            is ClippingEntity -> "clipping:$id"
            is ProgressEntity -> "place:$itemId"
            is ListeningPayload -> "listening:$clientId"
            else -> error("no row of the mirrors: $this")
        }

/** Rows of the mirrors, with the ids they had. */
@Serializable
internal data class LostRows(
    val reviews: List<ReviewEntity> = emptyList(),
    val reads: List<ReadEntity> = emptyList(),
    val folders: List<CollectionEntity> = emptyList(),
    val members: List<CollectionWorkEntity> = emptyList(),
    val hidden: List<HiddenWorkEntity> = emptyList(),
    val marks: List<AnnotationEntity> = emptyList(),
    val clippings: List<ClippingEntity> = emptyList(),
    val places: List<ProgressEntity> = emptyList(),
    /** Listening time that waits for its book. No mirror has it: it is only here when it was not sent. */
    val listening: List<ListeningPayload> = emptyList(),
) {
    val size: Int
        get() = counts().values.sum()

    fun counts(): Map<OutboxGroup, Int> =
        mapOf(
            OutboxGroup.Reviews to reviews.size + reads.size,
            OutboxGroup.Marks to marks.size,
            OutboxGroup.Clippings to clippings.size,
            OutboxGroup.Positions to places.size,
            OutboxGroup.Folders to folders.size + members.size,
            OutboxGroup.Hidden to hidden.size,
            OutboxGroup.Listening to listening.size,
        ).filterValues { it > 0 }

    inline fun select(which: (Any) -> Boolean) =
        LostRows(
            reviews.filter(which),
            reads.filter(which),
            folders.filter(which),
            members.filter(which),
            hidden.filter(which),
            marks.filter(which),
            clippings.filter(which),
            places.filter(which),
            listening.filter(which),
        )

    operator fun plus(other: LostRows) =
        LostRows(
            reviews + other.reviews,
            reads + other.reads,
            folders + other.folders,
            members + other.members,
            hidden + other.hidden,
            marks + other.marks,
            clippings + other.clippings,
            places + other.places,
            listening + other.listening,
        )
}

/** A book whose id, or that of one of its items, may be another's now: what it is known by, and what it is [found] as. */
@Serializable
internal data class LostBook(
    val work: Long,
    val title: String? = null,
    val names: Set<String> = emptySet(),
    val series: String? = null,
    val volume: Double? = null,
    val chapter: Double? = null,
    val items: List<LostItem> = emptyList(),
    val found: Long? = null,
)

@Serializable
internal data class LostItem(
    val id: Long,
    /** Null: only its id is known. */
    val kind: String? = null,
    val files: Int? = null,
    val pages: Int? = null,
    val found: Long? = null,
)

/** One restore of the server, until nothing of it is left to send. */
@Serializable
internal data class LostHistory(
    /** When this phone heard of it (milliseconds). */
    val id: Long,
    val knownUntil: Long,
    val knownItem: Long,
    val knownWork: Long,
    /** What the server had, and lost. */
    val asked: LostRows = LostRows(),
    /** What it never had. After a yes, all that still waits. */
    val unsent: LostRows = LostRows(),
    val answered: Boolean = false,
    val books: List<LostBook> = emptyList(),
    /** The folders the server does not have, by the id they had, and what those that were made again are now. */
    val lostFolders: Set<Long> = emptySet(),
    val folders: Map<Long, Long> = emptyMap(),
    /** Comics that became books of the phone, by the item they were: nothing but this tells them. */
    val comics: Set<Long> = emptySet(),
) {
    fun work(id: Long): Long? = if (id <= knownWork) id else books.firstOrNull { it.work == id }?.found

    fun item(id: Long): Long? = if (id <= knownItem) id else books.firstNotNullOfOrNull { b -> b.items.firstOrNull { it.id == id }?.found }

    fun folder(id: Long): Long? = folders[id] ?: id.takeIf { it !in lostFolders }

    /** Whether the folder [id] is still to be made: not when it was left out. */
    fun awaitsFolder(id: Long): Boolean = unsent.folders.any { it.id == id } || asked.folders.any { it.id == id }

    /** Whether the server can be told of [row] now: it has the book, and the folder the book is in. */
    fun canGo(row: Any): Boolean = hasBook(row) && (row !is CollectionWorkEntity || folder(row.collectionId) != null)

    /** Whether the server has the book [row] is about. */
    fun hasBook(row: Any): Boolean =
        when (row) {
            is ReviewEntity -> work(row.workId) != null
            is ReadEntity -> work(row.workId) != null
            is CollectionEntity -> true
            is CollectionWorkEntity -> work(row.workId) != null
            is HiddenWorkEntity -> work(row.workId) != null
            is AnnotationEntity -> item(row.itemId) != null
            is ClippingEntity -> row.itemId == null || (item(row.itemId) != null && work(row.workId) != null)
            is ProgressEntity -> item(row.itemId) != null
            is ListeningPayload -> item(row.itemId) != null
            else -> true
        }
}
