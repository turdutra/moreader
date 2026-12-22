package app.moreader.data.repo

import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import java.io.File

/**
 * Where downloaded books live: `cacheDir/books/<serverId>/` (ADR 0013). They are the account's data,
 * so signing out removes the whole tree, of every server: a book of user A must never be served to user B
 * on the same device (not even by the offline fallback of [BookRepository]).
 */
object BookCache {
    private val _changes = MutableStateFlow(0)

    /** Goes up whenever a book was added to the cache or left it: what lists them reads the folder again. */
    val changes: StateFlow<Int> = _changes

    fun changed() = _changes.update { it + 1 }

    /** The items with a whole book in [booksDir]. Reads the disk. */
    fun items(booksDir: File): Set<Long> =
        booksDir
            .list()
            ?.filterNot { it.endsWith(".etag") || it.endsWith(".part") }
            ?.mapNotNullTo(HashSet()) { it.substringBefore('-').toLongOrNull() }
            .orEmpty()

    fun root(cacheDir: File): File = File(cacheDir, "books")

    fun dirFor(
        cacheDir: File,
        serverId: Long,
    ): File = File(root(cacheDir), serverId.toString())

    /** Deletes every downloaded book (and its `.etag` and `.part` files). True when nothing is left. */
    fun clear(cacheDir: File): Boolean {
        val root = root(cacheDir)
        root.deleteRecursively()
        changed()
        return !root.exists()
    }
}
