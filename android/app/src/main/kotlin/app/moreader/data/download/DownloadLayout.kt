package app.moreader.data.download

import java.io.File

/**
 * Where downloads live: `filesDir/downloads/<serverId>/<userId>/<itemId>/`. App-private files storage, not the cache
 * (the system never evicts it), and the user id in the path: another account of the same device neither sees nor
 * reads them, and sign-out removes the whole tree ([clear]).
 */
object DownloadLayout {
    private const val ROOT = "downloads"

    fun root(filesDir: File) = File(filesDir, ROOT)

    fun userDir(
        filesDir: File,
        serverId: Long,
        userId: Long,
    ) = File(root(filesDir), "$serverId/$userId")

    fun itemDir(
        filesDir: File,
        serverId: Long,
        userId: Long,
        itemId: Long,
    ) = File(userDir(filesDir, serverId, userId), itemId.toString())

    const val MANIFEST = "manifest.json"
    const val COVER = "cover.img"

    fun fileName(
        fileId: Long,
        serverPath: String,
    ): String {
        val ext = serverPath
            .substringAfterLast(
                '/',
            ).substringAfterLast('.', "bin")
            .lowercase()
            .filter { it.isLetterOrDigit() }
            .ifEmpty { "bin" }
        return "f$fileId.$ext"
    }

    fun pageName(index: Int) = "p$index"

    /** Every download of every server and user (sign-out: the next user of the device must not be served them). */
    fun clear(filesDir: File) {
        root(filesDir).deleteRecursively()
    }

    /** Bytes under [dir] (finished files, `.part` files and sidecars). */
    fun sizeOf(dir: File): Long = dir.walkTopDown().filter { it.isFile }.sumOf { it.length() }
}
