package app.moreader.data.words

import app.moreader.data.api.ApiException
import app.moreader.data.api.ApiJson
import app.moreader.data.api.BadResponseException
import app.moreader.data.api.MoreaderApi
import app.moreader.data.api.WordDto
import app.moreader.data.api.WordPageDto
import app.moreader.data.db.JournalCacheEntity
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.lang.LookupQuery
import app.moreader.data.phone.PhoneIds
import app.moreader.data.sync.OutboxKinds
import app.moreader.data.sync.SyncWriter
import app.moreader.data.sync.WordCreateOp
import app.moreader.data.sync.WordIdOp
import app.moreader.data.sync.WordUpdateOp
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.map
import kotlinx.serialization.json.JsonObject
import java.io.File
import java.io.IOException
import java.util.UUID

/** A page of the list, and whether it is what the server said just now. */
data class WordList(
    val items: List<WordDto>,
    val total: Long,
    val offline: Boolean = false,
)

/**
 * The words that were looked up (ADR 0039). They are the server's; a look-up, a mark and a deletion go through the outbox,
 * and offline the list is the last answer there was.
 */
class WordRepository(
    private val db: MoreaderDatabase,
    private val serverId: Long,
    private val api: MoreaderApi,
    private val writer: SyncWriter,
    private val cacheDir: File,
    /** Whether the account wants its words kept. */
    private val wanted: suspend () -> Boolean,
    /** Sends the outbox, so that a list or an export has what was looked up offline. */
    private val flush: suspend () -> Unit = {},
    private val onUnauthorized: () -> Unit = {},
    private val clock: () -> Long = System::currentTimeMillis,
) {
    private val journal = db.journal()

    /** Whether the server has the list at all. */
    val available: Flow<Boolean> = journal.observeCache(serverId, FEATURE_KEY).map { it?.json == "true" }

    /**
     * "Look up" on [word] in a book. Nothing is kept unless the server has the list and the account wants it. The same word
     * waits only once. A book the server does not know (from the phone) gives the word no item and no place.
     */
    suspend fun looked(
        word: String,
        language: String?,
        sentence: String?,
        itemId: Long,
        locator: JsonObject?,
    ) {
        if (journal.cache(serverId, FEATURE_KEY)?.json != "true" || !wanted()) return
        // Without the punctuation around it, as it is looked up.
        val clean = LookupQuery.parse(word)?.shown ?: return
        if (clean.length > MAX_WORD) return
        val tongue = language?.replace('_', '-')?.takeIf { LANGUAGE_TAG.matches(it) } ?: "und"
        val known = itemId.takeIf { it > 0 && !PhoneIds.isPhone(it) }
        val op =
            WordCreateOp(
                id = UUID.randomUUID().toString(),
                word = clean,
                language = tongue,
                sentence = sentence?.takeIf { it.isNotBlank() },
                itemId = known,
                locator = locator.takeIf { known != null },
            )
        writer.queue(
            OutboxKinds.WORD_CREATE,
            WordCreateOp.serializer(),
            op,
            dedupeKey = "word:${tongue.substringBefore('-').lowercase()}:${clean.lowercase()}",
        )
    }

    /** @throws IOException when there is no server and nothing was kept. @throws ApiException */
    suspend fun list(
        query: String,
        known: Boolean?,
        offset: Int,
    ): WordList =
        try {
            flush()
            val page = api.words(query, known, PAGE, offset)
            if (query.isBlank() && known == null && offset == 0) keep(page)
            WordList(page.items, page.total)
        } catch (e: IOException) {
            stored(query, known, offset) ?: throw e
        } catch (e: BadResponseException) {
            stored(query, known, offset) ?: throw e
        } catch (e: ApiException) {
            if (e.isUnauthorized) onUnauthorized()
            throw e
        }

    private suspend fun keep(page: WordPageDto) =
        journal.putCache(JournalCacheEntity(serverId, KEY, ApiJson.encodeToString(WordPageDto.serializer(), page), clock()))

    private suspend fun cached(): WordPageDto? =
        journal.cache(serverId, KEY)?.let { row ->
            runCatching { ApiJson.decodeFromString(WordPageDto.serializer(), row.json) }.getOrNull()
        }

    private suspend fun stored(
        query: String,
        known: Boolean?,
        offset: Int,
    ): WordList? {
        val page = cached() ?: return null
        val words =
            page.items.filter {
                (known == null || it.known == known) &&
                    (
                        query.isBlank() || it.word.contains(query.trim(), ignoreCase = true) ||
                            it.sentence?.contains(query.trim(), true) == true
                    )
            }
        return WordList(words.drop(offset), words.size.toLong(), offline = true)
    }

    suspend fun setKnown(
        word: WordDto,
        known: Boolean,
    ) {
        writer.queue(OutboxKinds.WORD_UPDATE, WordUpdateOp.serializer(), WordUpdateOp(word.id, known), dedupeKey = "word-known:${word.id}")
        cached()?.let { page -> keep(page.copy(items = page.items.map { if (it.id == word.id) it.copy(known = known) else it })) }
    }

    suspend fun delete(word: WordDto) {
        writer.queue(OutboxKinds.WORD_DELETE, WordIdOp.serializer(), WordIdOp(word.id))
        cached()?.let { page ->
            val left = page.items.filterNot { it.id == word.id }
            keep(page.copy(items = left, total = page.total - (page.items.size - left.size)))
        }
    }

    /** The server's export, `csv` or `anki`, in the folder the share sheet may read. */
    suspend fun export(format: String): File {
        flush()
        val folder = File(cacheDir, "exports").apply { mkdirs() }
        val file = File(folder, if (format == "anki") "words-anki.txt" else "words.csv")
        api.exportWords(format, file)
        return file
    }

    companion object {
        /** In `journal_cache`. */
        const val KEY = "words"
        const val FEATURE_KEY = "feature_words"
        const val PAGE = 50
        const val MAX_WORD = 200

        /** What the server takes for a language. */
        private val LANGUAGE_TAG = Regex("[A-Za-z]{2,8}(-[A-Za-z0-9]{1,8})*")
    }
}
