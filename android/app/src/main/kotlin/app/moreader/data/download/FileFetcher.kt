package app.moreader.data.download

import app.moreader.data.api.ApiException
import app.moreader.data.api.isHeaderText
import app.moreader.data.net.forTransfers
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import okhttp3.Call
import okhttp3.HttpUrl
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.Response
import java.io.File
import java.io.IOException
import java.io.RandomAccessFile
import java.util.concurrent.TimeUnit
import kotlin.coroutines.coroutineContext

/** A file that is now complete on disk. */
data class Fetched(
    val etag: String,
    val bytes: Long,
    /** True when the file was already there and complete: nothing was transferred. */
    val alreadyThere: Boolean,
)

/**
 * Downloads one file into [File] with the app's one HTTP client ([OkHttpClient.newBuilder] keeps the cleartext guard,
 * the bearer token and the connection pool; only the 90 s call limit of a whole request goes, a book on a slow link
 * would hit it), **resumable**: the bytes arrive in `<file>.part`; after an interruption the next call continues
 * after what is there with `Range: bytes=<n>-` and `If-Range: <etag>` (the ETag is kept in `<file>.etag`), so a file that
 * changed on the server meanwhile comes whole instead of as a mix of two versions. Every answer is checked:
 *
 * - `206` must start where we asked, `200` (the server ignored the range, or the file changed) restarts from zero;
 * - `416` means the part is not usable: it is dropped and the file is fetched once from zero;
 * - at the end the size must be the one the server announced ([expectedSize]) or the part stays for the next try.
 */
class FileFetcher(
    client: OkHttpClient,
) {
    private val http =
        client.forTransfers()

    /**
     * @param expectedSize the size the server listed (0 = unknown, only the transfer length is checked)
     * @param onBytes the bytes of this file on disk so far
     * @throws IOException on a network error or a size that does not match
     * @throws ApiException on an error status
     */
    suspend fun fetch(
        url: HttpUrl,
        dest: File,
        expectedSize: Long,
        onBytes: suspend (done: Long) -> Unit = {},
    ): Fetched =
        withContext(Dispatchers.IO) {
            dest.parentFile?.mkdirs()
            val etagFile = File(dest.path + ".etag")
            val part = File(dest.path + ".part")
            if (dest.isFile && (expectedSize <= 0 || dest.length() == expectedSize) && etagFile.isFile) {
                return@withContext Fetched(etagFile.readText().trim(), dest.length(), alreadyThere = true)
            }
            dest.delete() // a file of the wrong size is not trusted
            for (round in 0..1) {
                try {
                    return@withContext attempt(url, dest, part, etagFile, expectedSize, onBytes)
                } catch (_: RestartException) {
                    part.delete()
                    etagFile.delete()
                }
            }
            throw DownloadException(DownloadError.RESUME_REFUSED, "The server keeps refusing to resume the download.")
        }

    private class RestartException : Exception()

    /** Runs [call] and [block] on its answer; cancelling the coroutine cancels the call (a read stuck on the network ends). */
    private suspend fun <T> withCall(
        call: Call,
        block: suspend (Response) -> T,
    ): T =
        coroutineScope {
            val watcher =
                launch(start = CoroutineStart.UNDISPATCHED) {
                    try {
                        awaitCancellation()
                    } finally {
                        call.cancel()
                    }
                }
            try {
                call.execute().use { block(it) }
            } finally {
                watcher.cancel()
            }
        }

    internal suspend fun check(
        url: HttpUrl,
        etag: String,
    ): Boolean? =
        withContext(Dispatchers.IO) {
            if (!isHeaderText(etag)) return@withContext null
            val request = Request
                .Builder()
                .url(url)
                .header("Range", "bytes=0-0")
                .header("If-None-Match", etag)
                .get()
                .build()
            withCall(http.newCall(request)) { response ->
                when (response.code) {
                    304 -> true
                    200, 206 -> response.header("ETag")?.let { it == etag }
                    404, 403 -> throw errorOf(response)
                    else -> null
                }
            }
        }

    private suspend fun attempt(
        url: HttpUrl,
        dest: File,
        part: File,
        etagFile: File,
        expectedSize: Long,
        onBytes: suspend (Long) -> Unit,
    ): Fetched {
        var have = if (part.isFile) part.length() else 0L
        // A damaged one is none: the part it belongs to cannot be continued then.
        val knownEtag = etagFile
            .takeIf { it.isFile }
            ?.readText()
            ?.trim()
            ?.takeIf(::isHeaderText)
            .orEmpty()
        if ((expectedSize > 0 && have > expectedSize) || (have > 0 && knownEtag.isEmpty())) {
            part.delete()
            have = 0
        }
        if (expectedSize > 0 && have == expectedSize) {
            // Everything arrived, the rename did not: finish it.
            return finish(dest, part, etagFile, expectedSize, knownEtag)
        }
        val builder = Request.Builder().url(url).header("Accept", "*/*")
        if (have > 0) {
            builder.header("Range", "bytes=$have-")
            builder.header("If-Range", knownEtag)
        }
        withCall(http.newCall(builder.get().build())) { response ->
            when (response.code) {
                206 -> {
                    val start = response
                        .header("Content-Range")
                        ?.substringAfter("bytes ", "")
                        ?.substringBefore('-')
                        ?.toLongOrNull()
                    if (start != have) throw RestartException()
                    write(response, part, append = true, have, onBytes)
                }

                200 -> {
                    // From zero: either a fresh download, or the server ignored the range or the file changed.
                    part.delete()
                    val etag = response.header("ETag").orEmpty()
                    etagFile.writeText(etag)
                    write(response, part, append = false, 0, onBytes)
                }

                416 -> {
                    throw RestartException()
                }

                else -> {
                    throw errorOf(response)
                }
            }
        }
        val etag = etagFile
            .takeIf { it.isFile }
            ?.readText()
            ?.trim()
            .orEmpty()
        return finish(dest, part, etagFile, expectedSize, etag)
    }

    private suspend fun write(
        response: Response,
        part: File,
        append: Boolean,
        have: Long,
        onBytes: suspend (Long) -> Unit,
    ) {
        var done = have
        val announced = response.body.contentLength()
        RandomAccessFile(part, "rw").use { out ->
            if (append) out.seek(have) else out.setLength(0)
            response.body.byteStream().use { input ->
                val buffer = ByteArray(64 * 1024)
                while (true) {
                    coroutineContext.ensureActive()
                    val n = input.read(buffer)
                    if (n < 0) break
                    out.write(buffer, 0, n)
                    done += n
                    onBytes(done)
                }
            }
            if (announced >= 0 &&
                done - have != announced
            ) {
                throw DownloadException(DownloadError.STOPPED_EARLY, "The download stopped early (${done - have} of $announced bytes).")
            }
        }
    }

    private fun finish(
        dest: File,
        part: File,
        etagFile: File,
        expectedSize: Long,
        etag: String,
    ): Fetched {
        val size = part.length()
        if (expectedSize > 0 && size != expectedSize) {
            if (size > expectedSize) part.delete() // too long: start again next time
            throw DownloadException(DownloadError.SIZE_MISMATCH, "The file has $size bytes, the server listed $expectedSize.")
        }
        if (!part.renameTo(dest)) {
            part.copyTo(dest, overwrite = true)
            part.delete()
        }
        if (!etagFile.isFile) etagFile.writeText(etag)
        return Fetched(etag, size, alreadyThere = false)
    }

    private fun errorOf(response: Response): ApiException = response.asApiException()
}

/** The error a file request was answered with. */
fun Response.asApiException(): ApiException {
    val text = runCatching { body.string() }.getOrDefault("")
    val error = Regex("\"error\"\\s*:\\s*\"([^\"]+)\"").find(text)?.groupValues?.get(1)
    return ApiException(code, error, "HTTP $code", header("Retry-After")?.toLongOrNull(), text.take(512))
}
