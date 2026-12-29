package app.moreader.data.repo

import app.moreader.data.api.FileDto
import java.util.concurrent.ConcurrentHashMap

/**
 * The files of items as the server listed them a moment ago. The page of a book asks for them to show their sizes, and
 * "Read" needs the same answer before it can ask for the book: one round trip less. Kept in memory, for one login.
 */
class RecentFiles(
    private val clock: () -> Long = System::currentTimeMillis,
) {
    private class Listed(
        val at: Long,
        val files: List<FileDto>,
    )

    private val lists = ConcurrentHashMap<Long, Listed>()

    fun put(
        itemId: Long,
        files: List<FileDto>,
    ) {
        lists[itemId] = Listed(clock(), files)
    }

    fun get(itemId: Long): List<FileDto>? = lists[itemId]?.takeIf { clock() - it.at in 0 until KEEP_MS }?.files

    fun forget(itemId: Long) {
        lists.remove(itemId)
    }

    private companion object {
        const val KEEP_MS = 10 * 60 * 1000L
    }
}
