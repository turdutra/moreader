package app.moreader.data.repo

import java.io.File

/**
 * Where downloaded books live: `cacheDir/books/<serverId>/` (ADR 0013). They are the account's data,
 * so signing out removes the whole tree, of every server: a book of user A must never be served to user B
 * on the same device (not even by the offline fallback of [BookRepository]).
 */
object BookCache {
    fun root(cacheDir: File): File = File(cacheDir, "books")

    fun dirFor(
        cacheDir: File,
        serverId: Long,
    ): File = File(root(cacheDir), serverId.toString())

    /** Deletes every downloaded book (and its `.etag` and `.part` files). True when nothing is left. */
    fun clear(cacheDir: File): Boolean {
        val root = root(cacheDir)
        root.deleteRecursively()
        return !root.exists()
    }
}
