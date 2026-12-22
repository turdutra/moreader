package app.moreader.data.repo

import app.moreader.data.api.ApiException
import app.moreader.data.api.ApiJson
import app.moreader.data.api.BadResponseException
import app.moreader.data.api.MoreaderApi
import app.moreader.data.api.SimilarBookDto
import app.moreader.data.api.SimilarBooksDto
import app.moreader.data.db.JournalCacheEntity
import app.moreader.data.db.JournalDao
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.flow
import java.io.IOException

/** A book of one of the rows: of the library ([workId]) or outside it ([externalId]). */
data class SimilarBook(
    val workId: Long? = null,
    val externalId: Long? = null,
    /** Who suggested a book outside the library: [externalId] is unique only together with it. */
    val provider: String? = null,
    val title: String,
    val authors: List<String> = emptyList(),
    val year: Long? = null,
    /** Of a book outside the library. */
    val description: String? = null,
    /** On this server, never another site. */
    val coverUrl: String? = null,
    /** The book's page on its provider's site; null when the server sent anything else. */
    val url: String? = null,
    /** The liked book behind a recommendation. */
    val because: String? = null,
)

/**
 * Similar books and "For you" (ADR 0027). The last answer of each is kept in the account's cache (wiped at sign-out
 * and resync), for at most [KEPT_BOOKS] book pages, and shown before and without the server's.
 */
class SimilarRepository(
    private val api: MoreaderApi,
    private val cache: JournalDao,
    private val mappers: Mappers,
    private val serverId: Long,
    private val userId: Long,
    private val onUnauthorized: () -> Unit = {},
    private val clock: () -> Long = System::currentTimeMillis,
    private val pendingDelayMs: Long = PENDING_DELAY_MS,
) {
    /** The books like [workId], or "For you" when it is null. A pending answer is asked for once more. */
    fun books(workId: Long?): Flow<List<SimilarBook>> =
        if (workId == null) {
            row("for-you:$userId") { api.recommendations().let { SimilarBooksDto(it.status, it.items) } }
        } else {
            row("$BOOK_PREFIX$userId:$workId") { api.similarBooks(workId) }
        }

    /** The books like a whole series, in the same way. */
    fun ofSeries(seriesId: Long): Flow<List<SimilarBook>> =
        row("$BOOK_PREFIX$userId:series-$seriesId") { api.similarToSeries(seriesId) }

    private fun row(
        key: String,
        ask: suspend () -> SimilarBooksDto,
    ): Flow<List<SimilarBook>> =
        flow {
            var shown = cache.cache(serverId, key)?.let { decode(it.json) }
            shown?.let { emit(toBooks(it.items)) }
            for (attempt in 1..2) {
                val answer =
                    try {
                        ask()
                    } catch (e: ApiException) {
                        // 404: an older server, or a book this user may no longer see.
                        if (e.status == 404) {
                            cache.deleteCache(serverId, key)
                            emit(emptyList())
                        } else if (e.status == 401) {
                            onUnauthorized()
                        }
                        return@flow
                    } catch (_: IOException) {
                        return@flow
                    } catch (_: BadResponseException) {
                        return@flow
                    }
                val pending = answer.status == "pending"
                // "Still looking" does not take away what is on screen or kept.
                if (!(pending && answer.items.size < (shown?.items?.size ?: 0))) {
                    shown = answer
                    store(key, answer)
                    emit(toBooks(answer.items))
                }
                if (!pending || attempt == 2) return@flow
                delay(pendingDelayMs)
            }
        }

    private suspend fun store(
        key: String,
        answer: SimilarBooksDto,
    ) {
        cache.upsertCache(JournalCacheEntity(serverId, key, ApiJson.encodeToString(SimilarBooksDto.serializer(), answer), clock()))
        cache.trimCache(serverId, "$BOOK_PREFIX%", KEPT_BOOKS)
    }

    private fun decode(json: String) = runCatching { ApiJson.decodeFromString(SimilarBooksDto.serializer(), json) }.getOrNull()

    private fun toBooks(items: List<SimilarBookDto>): List<SimilarBook> =
        items.mapNotNull { item ->
            val because = item.because.firstOrNull()?.title
            item.work?.let { work ->
                SimilarBook(
                    workId = work.id,
                    title = work.title,
                    authors = work.authors.map { it.name },
                    year = work.publishedYear,
                    coverUrl = work.coverUrl?.let { mappers.coverUrls(it).firstOrNull() },
                    because = because,
                )
            } ?: item.external?.let { book ->
                SimilarBook(
                    externalId = book.id,
                    provider = book.provider,
                    title = book.title,
                    authors = book.authors,
                    year = book.publishedYear,
                    description = book.description,
                    coverUrl = book.coverUrl?.let { api.resolve(it).toString() },
                    url = externalUrl(book.provider, book.url),
                    because = because,
                )
            }
        }

    companion object {
        const val KEPT_BOOKS = 50
        const val PENDING_DELAY_MS = 6_000L
        private const val BOOK_PREFIX = "similar:"

        /** [url] if it is an https page of [provider]'s own site, else null. */
        fun externalUrl(
            provider: String,
            url: String,
        ): String? =
            when (provider) {
                "hardcover" -> httpsPageOn(url, "hardcover.app")
                "anilist" -> httpsPageOn(url, "anilist.co")
                else -> null
            }
    }
}
