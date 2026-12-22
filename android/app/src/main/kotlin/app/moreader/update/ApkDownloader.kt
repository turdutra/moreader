package app.moreader.update

import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withContext
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.Request
import okhttp3.Response
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.security.MessageDigest

private const val BUFFER = 64 * 1024

/** Far above any APK of this app: a release that says more is not taken at its word. */
const val MAX_APK_BYTES = 300L * 1024 * 1024

/**
 * Downloads a release asset to a file and checks its SHA-256 against GitHub's. A broken or cancelled download leaves
 * `<name>.part`, which the next try continues with a Range request.
 */
class ApkDownloader(
    private val http: UpdateHttp,
    private val allowed: (HttpUrl) -> Boolean = ::isGitHubDownload,
    private val io: CoroutineDispatcher = Dispatchers.IO,
    private val hash: (File) -> String = ::sha256Of,
) {
    /**
     * The verified file [target]. Throws [UpdateException]. All of it runs on [io]: hashing an APK takes long enough to
     * freeze the screen.
     */
    suspend fun download(
        asset: GitHubAsset,
        target: File,
        onProgress: (received: Long, total: Long) -> Unit,
    ): File = withContext(io) { fetch(asset, target, onProgress) }

    private suspend fun fetch(
        asset: GitHubAsset,
        target: File,
        onProgress: (Long, Long) -> Unit,
    ): File {
        val expected = asset.sha256 ?: throw UpdateException(UpdateError.NoDigest)
        val url = asset.downloadUrl.toHttpUrlOrNull() ?: throw UpdateException(UpdateError.Server)
        if (asset.size !in 1..MAX_APK_BYTES) throw UpdateException(UpdateError.Server)
        val part = File(target.path + ".part")
        target.parentFile?.mkdirs()
        if (target.isFile) {
            if (hash(target) == expected) return target
            target.delete()
        }
        // A part that is already as long as the asset is either complete or wrong: no range to ask for.
        if (part.length() >= asset.size) {
            if (hash(part) == expected) return finish(part, target)
            part.delete()
        }
        var done = false
        var restarts = 0
        while (!done) {
            val have = part.length()
            val request =
                Request
                    .Builder()
                    .url(url)
                    // The bytes as they are: a range of a compressed answer would be of no use.
                    .header("Accept-Encoding", "identity")
                    .apply { if (have > 0) header("Range", "bytes=$have-") }
                    .build()
            done =
                try {
                    http.get(request, allowed) { response, ensureActive ->
                        save(response, part, have, asset.size, ensureActive, onProgress)
                    }
                } catch (e: UpdateException) {
                    throw e
                } catch (e: IOException) {
                    // A cancelled transfer fails with an IOException too: that is the cancellation, not an error.
                    currentCoroutineContext().ensureActive()
                    throw UpdateException(UpdateError.Offline, e)
                }
            if (!done && ++restarts > 1) throw UpdateException(UpdateError.Server)
        }
        if (hash(part) != expected) {
            part.delete()
            throw UpdateException(UpdateError.DigestMismatch)
        }
        return finish(part, target)
    }

    /** False: the range was refused, the part is gone and the download starts again. */
    private fun save(
        response: Response,
        part: File,
        have: Long,
        size: Long,
        ensureActive: () -> Unit,
        onProgress: (Long, Long) -> Unit,
    ): Boolean {
        val append =
            when {
                response.code == 206 && response.header("Content-Range")?.startsWith("bytes $have-") == true -> {
                    true
                }

                response.code == 200 -> {
                    false
                }

                response.code == 206 || response.code == 416 -> {
                    part.delete()
                    return false
                }

                else -> {
                    throw UpdateException(UpdateError.Server)
                }
            }
        var received = if (append) have else 0L
        val input = response.body.byteStream()
        val output =
            try {
                FileOutputStream(part, append)
            } catch (e: IOException) {
                throw UpdateException(UpdateError.Storage, e)
            }
        output.use {
            val buffer = ByteArray(BUFFER)
            while (true) {
                ensureActive()
                val count = input.read(buffer)
                if (count < 0) break
                received += count
                // More than GitHub said the file has: not the file, and no reason to fill the disk.
                if (received > size) {
                    part.delete()
                    throw UpdateException(UpdateError.DigestMismatch)
                }
                try {
                    output.write(buffer, 0, count)
                } catch (e: IOException) {
                    throw UpdateException(UpdateError.Storage, e)
                }
                onProgress(received, size)
            }
        }
        if (received < size) throw IOException("the download stopped early")
        return true
    }

    private fun finish(
        part: File,
        target: File,
    ): File {
        if (!part.renameTo(target)) throw UpdateException(UpdateError.Storage)
        return target
    }
}

private fun sha256Of(file: File): String {
    val digest = MessageDigest.getInstance("SHA-256")
    file.inputStream().use { input ->
        val buffer = ByteArray(BUFFER)
        while (true) {
            val count = input.read(buffer)
            if (count < 0) break
            digest.update(buffer, 0, count)
        }
    }
    return digest.digest().toHex()
}

internal fun ByteArray.toHex(): String = joinToString("") { "%02x".format(it) }
