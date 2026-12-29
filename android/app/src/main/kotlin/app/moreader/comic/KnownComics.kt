package app.moreader.comic

import app.moreader.data.api.WorkDetailDto
import app.moreader.data.model.ReadingDirection

/** What this phone keeps of a comic whose book was looked at here. */
data class KnownComic(
    val workId: Long,
    val title: String,
    val seriesId: Long?,
    val readingDirection: ReadingDirection?,
    /** How many pages the server counted; null when it did not say. */
    val pages: Int?,
)

/** The comics this phone knows from their books' pages, so that one opens before the server has answered (ADR 0035). */
interface KnownComics {
    /** From this phone alone; null when the book was never looked at here. */
    suspend fun find(itemId: Long): KnownComic?

    /** The book an item belongs to, when that much is known. */
    suspend fun workOf(itemId: Long): Long?

    /** Keeps what the server says about a book, for the next time. */
    suspend fun keep(work: WorkDetailDto)
}
