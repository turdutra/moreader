package app.moreader.data.journal

import androidx.room.withTransaction
import app.moreader.data.api.ApiException
import app.moreader.data.api.BadResponseException
import app.moreader.data.api.ClippingRectDto
import app.moreader.data.api.MoreaderApi
import app.moreader.data.db.ClippingEntity
import app.moreader.data.db.JournalWorkEntity
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.model.ClippingKind
import app.moreader.data.phone.PhoneIds
import app.moreader.data.sync.ClippingCreateOp
import app.moreader.data.sync.ClippingIdOp
import app.moreader.data.sync.ClippingUpdateOp
import app.moreader.data.sync.OutboxKinds
import app.moreader.data.sync.SyncWriter
import app.moreader.data.sync.truncateUtf8
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.async
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.put
import java.io.IOException
import java.util.UUID
import java.util.concurrent.ConcurrentHashMap
import kotlin.coroutines.cancellation.CancellationException

/** How a save ended. */
sealed interface ClipResult {
    data class Saved(
        val id: String,
    ) : ClipResult

    data class Refused(
        val reason: ClipRefusal,
    ) : ClipResult
}

enum class ClipRefusal {
    /** The words are longer than the 4 KiB a quote may hold, or there are none. */
    TextTooLong,

    /** The item has 5000 clippings already. */
    TooMany,

    /** Which book this item belongs to is not known on this phone and the server cannot be asked. */
    UnknownBook,

    /** The phone could not store it. */
    Failed,
}

/**
 * Clippings (ADR 0023), offline first like everything personal (ADR 0015): Room is written at once, the outbox carries
 * the change and `/me/changes` brings the other devices' clippings. Ids are UUIDs made here, so a retried create is
 * harmless.
 */
class ClippingRepository(
    private val db: MoreaderDatabase,
    private val writer: SyncWriter,
    private val userId: Long,
    private val api: MoreaderApi,
    private val clock: () -> Long = { System.currentTimeMillis() / 1000 },
    private val newId: () -> String = { UUID.randomUUID().toString() },
) {
    private val journal = db.journal()
    private val serverId get() = writer.serverId

    /**
     * Whose rows an item's clippings are: a book from the phone (ADR 0024) keeps its own, under the owner every phone
     * book has, and nothing about it is sent until the book is linked to the server's copy.
     */
    private fun ownerOf(itemId: Long) = if (PhoneIds.isPhone(itemId)) PhoneIds.SERVER_ID else serverId

    /** A clipping of the server's books or of the phone's. */
    private suspend fun find(id: String): ClippingEntity? = journal.clipping(serverId, id) ?: journal.clipping(PhoneIds.SERVER_ID, id)

    private val _saved = MutableSharedFlow<String>(extraBufferCapacity = 4)

    /** The id of each clipping the user just saved: the snackbar "Saved to your Journal" listens. */
    val saved: SharedFlow<String> = _saved

    fun observeAll(): Flow<List<Clipping>> = journal.observeClippings(serverId).map { rows -> rows.map { it.toClipping() } }

    /** How many clippings of the server's book [workId] there are. */
    fun observeCount(workId: Long): Flow<Int> = journal.observeWorkClippingCount(serverId, workId).distinctUntilChanged()

    fun observeItem(itemId: Long): Flow<List<Clipping>> =
        journal.observeItemClippings(ownerOf(itemId), itemId).map { rows -> rows.map { it.toClipping() } }

    suspend fun get(id: String): Clipping? = find(id)?.takeIf { !it.deleted }?.toClipping()

    /** Selected text, or a highlight copied into a clipping ([highlightId]: a second save returns the first). */
    suspend fun saveQuote(
        itemId: Long,
        locator: JsonObject,
        highlightId: String? = null,
        note: String? = null,
        id: String? = null,
    ): ClipResult {
        if (highlightId != null) {
            journal.clippingOfHighlight(ownerOf(itemId), itemId, highlightId)?.let {
                addToNote(it, note)
                _saved.tryEmit(it.id)
                return ClipResult.Saved(it.id)
            }
        }
        quoteRefusal(locator)?.let { return ClipResult.Refused(it) }
        val words = wordsOf(locator)
        return add(itemId, ClippingKind.Quote, locator = locator, quote = words, highlightId = highlightId, note = note, id = id)
    }

    /** Why these words cannot be a quote, before a note is asked for; null when they can. */
    fun quoteRefusal(locator: JsonObject): ClipRefusal? {
        val words = wordsOf(locator)
        return ClipRefusal.TextTooLong.takeIf { words.isNullOrBlank() || words.toByteArray().size > MAX_QUOTE_BYTES }
    }

    /** A highlight saved again with a note: the note goes under the one its clipping has, as on the web. */
    private suspend fun addToNote(
        row: ClippingEntity,
        note: String?,
    ) {
        val typed = note.clean() ?: return
        val old = row.note
        if (old == typed || old?.endsWith("\n$typed") == true) return
        setNote(row.id, listOfNotNull(old, typed).joinToString("\n"))
    }

    private fun wordsOf(locator: JsonObject): String? =
        ((locator["text"] as? JsonObject)?.get("highlight") as? JsonPrimitive)?.contentOrNull

    /** A whole page of a comic or PDF; [pageIndex] is 0 for the first. */
    suspend fun savePage(
        itemId: Long,
        pageIndex: Int,
        note: String? = null,
        id: String? = null,
    ): ClipResult = add(itemId, ClippingKind.Page, pageIndex = pageIndex.toLong(), note = note, id = id)

    /** A part of a page of a comic or PDF. */
    suspend fun saveRegion(
        itemId: Long,
        pageIndex: Int,
        rect: PageRect,
        note: String? = null,
    ): ClipResult = add(itemId, ClippingKind.Region, pageIndex = pageIndex.toLong(), rect = rect, note = note)

    /** What was just heard: from [startS] for [spanS] seconds. */
    suspend fun saveMoment(
        itemId: Long,
        startS: Double,
        spanS: Double,
        note: String? = null,
        id: String? = null,
    ): ClipResult =
        add(
            itemId,
            ClippingKind.Moment,
            positionS = startS.coerceAtLeast(0.0),
            spanS = spanS.coerceIn(1.0, MAX_SPAN_S),
            note = note,
            id = id,
        )

    /** Sets the note (blank or null removes it). */
    suspend fun setNote(
        id: String,
        note: String?,
    ) {
        val row = find(id)?.takeIf { !it.deleted } ?: return
        val text = note.clean()
        if (text == row.note) return
        val fields: JsonObject = buildJsonObject { put("note", text?.let(::JsonPrimitive) ?: JsonNull) }
        val phone = row.serverId == PhoneIds.SERVER_ID
        db.withTransaction {
            journal.upsertClipping(row.copy(note = text, updatedAt = clock()))
            if (!phone) {
                writer.queue(OutboxKinds.CLIPPING_UPDATE, ClippingUpdateOp.serializer(), ClippingUpdateOp(id, fields), wake = false)
            }
        }
        if (!phone) writer.wake()
    }

    private val running = ConcurrentHashMap<String, Deferred<ClipResult>>()

    /** The save started for [key] that nobody has taken the answer of. */
    fun running(key: String): Deferred<ClipResult>? = running[key]

    /**
     * Runs [save] in [scope], which outlives the screen that asked: it is not cut short when that goes, and
     * [running] gives it to the screen made again. Call [taken] with the answer.
     */
    fun start(
        key: String,
        scope: CoroutineScope,
        save: suspend () -> ClipResult,
    ): Deferred<ClipResult> =
        running.getOrPut(key) {
            scope.async {
                try {
                    save()
                } catch (e: CancellationException) {
                    throw e
                } catch (_: Exception) {
                    ClipResult.Refused(ClipRefusal.Failed)
                }
            }
        }

    fun taken(key: String) {
        running.remove(key)
    }

    suspend fun remove(id: String) {
        val row = find(id)?.takeIf { !it.deleted } ?: return
        val phone = row.serverId == PhoneIds.SERVER_ID
        db.withTransaction {
            journal.upsertClipping(row.copy(deleted = true, updatedAt = clock()))
            if (!phone) writer.queue(OutboxKinds.CLIPPING_DELETE, ClippingIdOp.serializer(), ClippingIdOp(id), wake = false)
        }
        if (!phone) writer.wake()
    }

    private suspend fun add(
        itemId: Long,
        kind: ClippingKind,
        locator: JsonObject? = null,
        quote: String? = null,
        highlightId: String? = null,
        note: String? = null,
        pageIndex: Long? = null,
        rect: PageRect? = null,
        positionS: Double? = null,
        spanS: Double? = null,
        /** Given by a caller that may ask twice: the same id is stored once. */
        id: String? = null,
    ): ClipResult {
        val owner = ownerOf(itemId)
        if (id != null && journal.clipping(owner, id) != null) return ClipResult.Saved(id)
        if (journal.countItemClippings(owner, itemId) >= MAX_PER_ITEM) return ClipResult.Refused(ClipRefusal.TooMany)
        val (workId, itemKind) = itemOf(itemId) ?: return ClipResult.Refused(ClipRefusal.UnknownBook)
        val made = id ?: newId()
        val now = clock()
        val text = note.clean()
        val row =
            ClippingEntity(
                serverId = owner,
                id = made,
                workId = workId,
                itemId = itemId,
                itemKind = itemKind,
                kind = kind.wire,
                quote = quote,
                note = text,
                locatorJson = locator?.toString(),
                pageIndex = pageIndex,
                rectX = rect?.x,
                rectY = rect?.y,
                rectW = rect?.w,
                rectH = rect?.h,
                positionS = positionS,
                spanS = spanS,
                sourceHighlightId = highlightId,
                createdAt = now,
                updatedAt = now,
                deleted = false,
            )
        val op =
            ClippingCreateOp(
                itemId = itemId,
                id = made,
                kind = kind,
                note = text,
                locator = locator,
                pageIndex = pageIndex,
                rect = rect?.let { ClippingRectDto(it.x, it.y, it.w, it.h) },
                positionS = positionS,
                spanS = spanS,
                sourceHighlightId = highlightId,
            )
        // The row and what sends it are stored together, or neither: a save cut short leaves nothing behind.
        db.withTransaction {
            journal.upsertClipping(row)
            // A phone book's stays on the phone: the linker sends it when (and if) the book becomes the server's.
            if (owner != PhoneIds.SERVER_ID) {
                rememberBook(workId)
                writer.queue(OutboxKinds.CLIPPING_CREATE, ClippingCreateOp.serializer(), op, wake = false)
            }
        }
        if (owner != PhoneIds.SERVER_ID) writer.wake()
        _saved.tryEmit(made)
        return ClipResult.Saved(made)
    }

    /** The book of an item and the item's kind: from the library cache, the downloads, or else the server. */
    private suspend fun itemOf(itemId: Long): Pair<Long, String>? {
        // A book from the phone has no work: its clippings are filed under its own (negative) item id.
        if (PhoneIds.isPhone(itemId)) return db.phone().get(PhoneIds.rowId(itemId))?.let { itemId to it.kind }
        db.library().item(serverId, itemId)?.let { return it.workId to it.kind }
        db.downloads().get(serverId, userId, itemId)?.let { return it.workId to it.kind }
        return try {
            api.item(itemId).let { it.workId to it.kind.wire }
        } catch (_: IOException) {
            null
        } catch (_: ApiException) {
            null
        } catch (_: BadResponseException) {
            null
        }
    }

    /** Keeps the title and cover of a book with a clipping, so the Journal names it offline. */
    private suspend fun rememberBook(workId: Long) {
        val work = db.library().work(serverId, workId) ?: return
        journal.upsertJournalWorks(
            listOf(
                JournalWorkEntity(
                    serverId,
                    workId,
                    work.title,
                    JournalNames.fromContributors(work.contributorsJson),
                    work.coverPath,
                    seriesId = work.seriesId,
                    seriesName = work.seriesName,
                    seriesIndex = work.seriesIndex,
                    volumeNumber = work.volumeNumber,
                    chapterNumber = work.chapterNumber,
                    comic = ",comic," in work.kinds,
                ),
            ),
        )
    }

    private fun String?.clean(): String? = this?.trim()?.takeIf { it.isNotEmpty() }?.truncateUtf8(MAX_NOTE_BYTES)

    companion object {
        const val MAX_QUOTE_BYTES = 4 * 1024
        const val MAX_NOTE_BYTES = 10 * 1024
        const val MAX_PER_ITEM = 5000
        const val MAX_SPAN_S = 3600.0
        const val DEFAULT_SPAN_S = 30.0
    }
}
