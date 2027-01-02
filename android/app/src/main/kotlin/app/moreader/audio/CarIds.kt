package app.moreader.audio

import app.moreader.data.phone.PhoneIds

/**
 * The media ids of the car's tree. A book is `w<work>` or `i<item>` (negative for a book from the phone); `play/<book>`
 * and `play/<book>/<chapter>` play it, `book/<book>` lists its chapters.
 */
object CarIds {
    const val ROOT = "root"
    const val READING = "reading"
    const val RECENT = "recent"
    const val SERIES = "series"
    const val PHONE = "phone"
    const val MESSAGE = "message"

    data class Book(
        val workId: Long? = null,
        val itemId: Long? = null,
    ) {
        val key: String get() = if (itemId != null) "i$itemId" else "w$workId"
    }

    fun parseBook(key: String): Book? {
        val id = key.drop(1).toLongOrNull() ?: return null
        return when (key.firstOrNull()) {
            'w' -> Book(workId = id)
            'i' -> Book(itemId = id)
            else -> null
        }
    }

    fun play(
        book: Book,
        chapter: Int? = null,
    ) = "play/${book.key}" + (chapter?.let { "/$it" } ?: "")

    fun folder(book: Book) = "book/${book.key}"

    fun seriesFolder(seriesId: Long) = "series/$seriesId"

    data class Play(
        val book: Book,
        val chapter: Int?,
    )

    fun parsePlay(mediaId: String): Play? {
        val parts = mediaId.split('/')
        if (parts.size !in 2..3 || parts[0] != "play") return null
        val book = parseBook(parts[1]) ?: return null
        val chapter = parts.getOrNull(2)?.let { it.toIntOrNull() ?: return null }
        return Play(book, chapter)
    }

    /** The cover of a book: a book from the phone by its item, a server's by its work. */
    fun coverKey(
        workId: Long,
        itemId: Long,
    ) = if (PhoneIds.isPhone(itemId)) "i$itemId" else "w$workId"
}
