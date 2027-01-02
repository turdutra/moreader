package app.moreader.data.instep

import app.moreader.data.api.ApiException
import app.moreader.data.api.ApiJson
import app.moreader.data.api.BadResponseException
import app.moreader.data.api.InStepDto
import app.moreader.data.api.MoreaderApi
import app.moreader.data.api.ProgressInfoDto
import app.moreader.data.db.JournalCacheEntity
import app.moreader.data.db.JournalDao
import app.moreader.data.phone.PhoneIds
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
) {
    /** Asks the server and keeps what it says; null when the two cannot be matched. Throws when it cannot be asked. */
    suspend fun refresh(itemId: Long): InStepDto? {
        if (PhoneIds.isPhone(itemId)) return null
        val map = api.inStep(api.item(itemId).workId, itemId)
        if (map == null) {
            cache.deleteCache(serverId, key(itemId))
        } else {
            val json = ApiJson.encodeToString(InStepDto.serializer(), map)
            for (id in listOf(map.ebookItemId, map.audioItemId)) {
                cache.upsertCache(JournalCacheEntity(serverId, key(id), json, clock()))
            }
        }
        return map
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
    suspend fun kept(itemId: Long): InStepDto? =
        cache.cache(serverId, key(itemId))?.let {
            runCatching { ApiJson.decodeFromString(InStepDto.serializer(), it.json) }.getOrNull()
        }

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

    private fun declinedKey(itemId: Long) = "instep-declined:$itemId"

    private companion object {
        /** How far the other place has to move (seconds) to be offered again. */
        const val MOVED_S = 60.0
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
            map
                .toMap()
                .readingOffer(here, progressOf(itemId), progressOf(map.audioItemId))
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
            map
                .toMap()
                .listeningOffer(hereS, progressOf(map.ebookItemId), progressOf(itemId))
                ?.takeUnless { !wanted && store.declined(itemId, it.seconds) }
                ?.copy(asked = wanted)
        }
    }

    override suspend fun forBook(ebookId: Long): InStepEntry? =
        quietly {
            val dto = store.map(ebookId)?.takeIf { it.ebookItemId == ebookId } ?: return@quietly null
            val map = dto.toMap()
            val ebook = progressOf(ebookId)
            val audio = progressOf(dto.audioItemId)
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

    /** A failure of any of it is no offer: a book opens all the same. */
    private suspend fun <T> quietly(find: suspend () -> T?): T? =
        try {
            find()
        } catch (_: java.io.IOException) {
            null
        } catch (_: ApiException) {
            null
        } catch (_: BadResponseException) {
            null
        }
}
