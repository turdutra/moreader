package app.moreader.data.instep

import android.database.SQLException
import android.database.sqlite.SQLiteException
import android.util.Log
import app.moreader.data.api.ApiException
import app.moreader.data.api.ApiJson
import app.moreader.data.api.BadResponseException
import app.moreader.data.api.InStepAnswer
import app.moreader.data.api.InStepDto
import app.moreader.data.api.MoreaderApi
import app.moreader.data.api.ProgressInfoDto
import app.moreader.data.db.JournalCacheEntity
import app.moreader.data.db.JournalDao
import app.moreader.data.phone.PhoneIds
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import okio.utf8Size
import java.util.concurrent.atomic.AtomicInteger
import kotlin.math.abs

/**
 * The maps of the books on this phone (ADR 0040), kept in Room's cache under both items' ids so that a downloaded book
 * has its offer without the server, and what the user turned down.
 */
class InStepStore(
    private val api: MoreaderApi,
    private val cache: JournalDao,
    private val serverId: Long,
    private val clock: () -> Long = System::currentTimeMillis,
    /** The book an item is in, as far as this phone knows: the server is asked only when it does not. */
    private val knownWork: suspend (itemId: Long) -> Long? = { null },
) {
    /** What the server said to the one who asked first, for those who wait meanwhile. */
    private class Heard(
        val itemId: Long,
        val map: InStepDto?,
    )

    private val turn = Mutex()
    private val waiting = AtomicInteger()

    @Volatile
    private var heard: Heard? = null

    /**
     * Asks the server and keeps what it says; null when the two cannot be matched. Throws when it cannot be asked. A book that
     * opens asks for the question about its place and for "Listen" at the same moment: that is one request.
     */
    suspend fun refresh(itemId: Long): InStepDto? {
        if (PhoneIds.isPhone(itemId)) return null
        waiting.incrementAndGet()
        try {
            return turn.withLock {
                val said = heard?.takeIf { it.itemId == itemId } ?: Heard(itemId, ask(itemId)).also { heard = it }
                said.map
            }
        } finally {
            // The map of a whole book is not small: it stays with who uses it.
            if (waiting.decrementAndGet() == 0) heard = null
        }
    }

    /** The book [itemId] is in. */
    suspend fun workOf(itemId: Long): Long = knownWork(itemId) ?: api.item(itemId).workId

    private suspend fun ask(itemId: Long): InStepDto? {
        val rows = stored(itemId)
        val stored = rows[key(itemId)]?.let { read(it) }
        val etag = rows[etagKey(itemId)]?.takeIf { stored != null && it.isNotEmpty() }
        val known = knownWork(itemId)
        val work = known ?: api.item(itemId).workId
        var answer = api.inStep(work, itemId, etag)
        if (answer is InStepAnswer.NotFound && known != null) {
            // The item may be in another book by now.
            val now = api.item(itemId).workId
            if (now != known) answer = api.inStep(now, itemId, etag)
        }
        return when (answer) {
            InStepAnswer.Unchanged -> {
                stored
            }

            is InStepAnswer.Found -> {
                answer.map.also { map -> keep(map, answer.text, answer.etag) }
            }

            InStepAnswer.None, InStepAnswer.NotFound -> {
                if (rows.isNotEmpty()) cache.deleteCaches(serverId, listOf(key(itemId), etagKey(itemId)))
                null
            }
        }
    }

    /** The map of [itemId] and its `ETag` as they are kept, by key. */
    private suspend fun stored(itemId: Long): Map<String, String> {
        val keys = listOf(key(itemId), etagKey(itemId))
        return try {
            cache.caches(serverId, keys).associate { it.key to it.json }
        } catch (e: SQLiteException) {
            // Longer than Android gives back in one row: it can only go.
            Log.w("InStepStore", "the map of $itemId cannot be read back", e)
            cache.deleteCaches(serverId, keys)
            emptyMap()
        }
    }

    /**
     * The `ETag` is stored with the very text it is of. A map that is too long to be read back is not kept, and is asked for
     * each time: a few books have as many sentences. Nor is one that the phone has no room for.
     */
    private suspend fun keep(
        map: InStepDto,
        text: String,
        etag: String?,
    ) {
        val items = listOf(map.ebookItemId, map.audioItemId)
        try {
            if (text.utf8Size() > MAX_ROW_BYTES) {
                cache.deleteCaches(serverId, items.flatMap { listOf(key(it), etagKey(it)) })
                return
            }
            cache.putCaches(
                items.flatMap { id ->
                    listOf(
                        JournalCacheEntity(serverId, key(id), text, clock()),
                        JournalCacheEntity(serverId, etagKey(id), etag.orEmpty(), clock()),
                    )
                },
            )
        } catch (e: SQLiteException) {
            Log.w("InStepStore", "the map of ${map.ebookItemId} is not kept", e)
        }
    }

    /** The map of [itemId]: the server's, or the one kept when it cannot be asked. */
    suspend fun map(itemId: Long): InStepDto? {
        if (PhoneIds.isPhone(itemId)) return null
        return try {
            refresh(itemId)
        } catch (_: java.io.IOException) {
            kept(itemId)
        } catch (_: ApiException) {
            kept(itemId)
        } catch (_: BadResponseException) {
            kept(itemId)
        }
    }

    /** The map of [itemId] as it was last heard. */
    suspend fun kept(itemId: Long): InStepDto? = stored(itemId)[key(itemId)]?.let { read(it) }

    private suspend fun read(text: String): InStepDto? =
        withContext(Dispatchers.Default) { runCatching { ApiJson.decodeFromString(InStepDto.serializer(), text) }.getOrNull() }

    /** The offer made in [itemId] was turned down: not made again until the other place moves. */
    suspend fun decline(
        itemId: Long,
        seconds: Double,
    ) = cache.upsertCache(JournalCacheEntity(serverId, declinedKey(itemId), seconds.toString(), clock()))

    suspend fun declined(
        itemId: Long,
        seconds: Double,
    ): Boolean {
        val at = cache.cache(serverId, declinedKey(itemId))?.json?.toDoubleOrNull() ?: return false
        return abs(at - seconds) < MOVED_S
    }

    private fun key(itemId: Long) = "instep:$itemId"

    private fun etagKey(itemId: Long) = "instep-etag:$itemId"

    private fun declinedKey(itemId: Long) = "instep-declined:$itemId"

    private companion object {
        /** How far the other place has to move (seconds) to be offered again. */
        const val MOVED_S = 60.0

        /** Android gives back at most 2 MB in one row, and throws for more. */
        const val MAX_ROW_BYTES = 1_800_000L
    }
}

/** What the reader, the player and the page of a book ask. */
interface InStepPort {
    /**
     * Where listening got to, for the reader of [itemId] at [here]. After [ask] the offer says it was asked for, and
     * what was declined counts again.
     */
    suspend fun forReading(
        itemId: Long,
        here: InStepPlace?,
    ): InStepOffer?

    /** Where reading got to, for the player of [itemId] at [hereS] seconds. */
    suspend fun forListening(
        itemId: Long,
        hereS: Double,
    ): InStepOffer?

    /** What the page of a book offers of its EPUB [ebookId] and its audiobook, if anything. */
    suspend fun forBook(ebookId: Long): InStepEntry?

    /** The user chose the entry of [forBook]: the next offer for [itemId] is taken. */
    fun ask(itemId: Long)

    fun isAsked(itemId: Long): Boolean

    suspend fun decline(
        itemId: Long,
        seconds: Double,
    )
}

/** [InStepPort] over the maps and the positions: [progressOf] asks the server and falls back to Room. */
class InStepOffers(
    private val store: InStepStore,
    private val progressOf: suspend (itemId: Long) -> ProgressInfoDto?,
) : InStepPort {
    private val asked = java.util.concurrent.ConcurrentHashMap
        .newKeySet<Long>()

    override fun ask(itemId: Long) {
        asked.add(itemId)
    }

    override fun isAsked(itemId: Long) = itemId in asked

    override suspend fun forReading(
        itemId: Long,
        here: InStepPlace?,
    ): InStepOffer? {
        val wanted = asked.remove(itemId)
        return quietly {
            val map = store.map(itemId)?.takeIf { it.ebookItemId == itemId } ?: return@quietly null
            val (ebook, audio) = places(map)
            map
                .toMap()
                .readingOffer(here, ebook, audio)
                ?.takeUnless { !wanted && store.declined(itemId, it.seconds) }
                ?.copy(asked = wanted)
        }
    }

    override suspend fun forListening(
        itemId: Long,
        hereS: Double,
    ): InStepOffer? {
        val wanted = asked.remove(itemId)
        return quietly {
            val map = store.map(itemId)?.takeIf { it.audioItemId == itemId } ?: return@quietly null
            val (ebook, audio) = places(map)
            map
                .toMap()
                .listeningOffer(hereS, ebook, audio)
                ?.takeUnless { !wanted && store.declined(itemId, it.seconds) }
                ?.copy(asked = wanted)
        }
    }

    override suspend fun forBook(ebookId: Long): InStepEntry? =
        quietly {
            val dto = store.map(ebookId)?.takeIf { it.ebookItemId == ebookId } ?: return@quietly null
            val map = dto.toMap()
            val (ebook, audio) = places(dto)
            when {
                map.readingOffer(placeOfProgress(ebook), ebook, audio) != null -> InStepEntry(ebookId, read = true)
                map.listeningOffer(audio?.positionS ?: 0.0, ebook, audio) != null -> InStepEntry(dto.audioItemId, read = false)
                else -> null
            }
        }

    override suspend fun decline(
        itemId: Long,
        seconds: Double,
    ) = store.decline(itemId, seconds)

    /** The places in the ebook and the audiobook, asked for together. */
    private suspend fun places(map: InStepDto): Pair<ProgressInfoDto?, ProgressInfoDto?> =
        coroutineScope {
            val audio = async { progressOf(map.audioItemId) }
            progressOf(map.ebookItemId) to audio.await()
        }

    /** A failure of any of it is no offer: a book opens all the same. Off the main thread: a map can have an anchor a sentence. */
    private suspend fun <T> quietly(find: suspend () -> T?): T? =
        try {
            withContext(Dispatchers.Default) { find() }
        } catch (_: java.io.IOException) {
            null
        } catch (_: ApiException) {
            null
        } catch (_: BadResponseException) {
            null
        } catch (_: SQLException) {
            null // a full phone keeps no place that was asked for
        }
}
