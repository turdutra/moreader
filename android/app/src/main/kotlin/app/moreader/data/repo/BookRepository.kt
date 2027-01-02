package app.moreader.data.repo

import app.moreader.data.api.ApiException
import app.moreader.data.api.BadResponseException
import app.moreader.data.api.FileDto
import app.moreader.data.api.MoreaderApi
import app.moreader.data.api.ProgressInfoDto
import app.moreader.data.api.PutProgressRequestDto
import app.moreader.data.api.PutProgressResult
import app.moreader.data.download.LocalDownloads
import app.moreader.data.model.ItemKind
import app.moreader.data.phone.PhoneIds
import app.moreader.data.sync.ProgressStore
import app.moreader.feature.reader.BookFormat
import app.moreader.feature.reader.locator.BookPosition
import app.moreader.feature.reader.locator.isFor
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.job
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import java.io.File
import java.io.IOException
import java.util.concurrent.ConcurrentHashMap

/** The ebook formats the reader opens (`ItemKind` as the reader's [BookFormat]); null for audio and the rest. */
fun ItemKind.toBookFormat(): BookFormat? =
    when (this) {
        ItemKind.Epub -> BookFormat.Epub
        ItemKind.Pdf -> BookFormat.Pdf
        ItemKind.Mobi -> BookFormat.Mobi
        ItemKind.Fb2 -> BookFormat.Fb2
        else -> null
    }

/** A book on the device: the file (in the app's cache), its format, and the file name the server knows it by. */
data class LocalBook(
    val file: File,
    val format: BookFormat,
    val sourceName: String,
    /** Not all of it is here yet: [file] is where it will be. Whoever got it closes it. */
    val arriving: ArrivingBook? = null,
)

/** The item has no file on disk right now (all of them are missing on the server). */
class NoReadableFileException : IOException("The server has no file for this book right now.")

/** What saving a position led to. */
sealed interface SaveOutcome {
    data object Saved : SaveOutcome

    /** The server holds a newer position (another device read on): offer it to the reader. */
    data class Newer(
        val current: ProgressInfoDto,
    ) : SaveOutcome

    data class Failed(
        val error: Throwable,
    ) : SaveOutcome
}

/**
 * Books and reading positions of one server: finds the file of an item, downloads it with the app's
 * own HTTP client into the cache (Readium and the WebView reader both read local files, ADR 0013),
 * and reads and writes the position.
 *
 * Downloaded books are cache, not downloads for offline use (that is phase 7): they are re-checked
 * with the server's ETag on every open, an open book whose server is unreachable still opens from
 * the cache, and the cache is trimmed to [maxCachedBooks] books.
 */
class BookRepository(
    private val api: MoreaderApi,
    private val booksDir: File,
    private val onUnauthorized: () -> Unit,
    private val clock: () -> Long = { System.currentTimeMillis() / 1000 },
    private val maxCachedBooks: Int = 6,
    /** Books the user downloaded for offline use (phase 7): opened from there, before and instead of the cache. */
    private val downloads: LocalDownloads? = null,
    /** Positions, offline first: read and written through Room and the outbox. */
    private val progress: ProgressStore? = null,
    /** Whether the login this is for is still signed in: a download that ends after it is not kept. */
    private val signedIn: () -> Boolean = { true },
    /** The files the page of a book has just been told of. */
    private val recentFiles: RecentFiles? = null,
) {
    private companion object {
        /** By cache folder and item: shared by every repository, as they share the files. */
        val preparing = ConcurrentHashMap<String, Mutex>()

        /** The books that are being read while they are on their way, by the same key. */
        val arriving = ConcurrentHashMap<String, ArrivingBook>()

        /** The names of their files, from before there is one. */
        val arrivingFiles: MutableSet<String> = ConcurrentHashMap.newKeySet()

        const val ARRIVING = ".arriving.part"
    }

    private fun key(itemId: Long) = "${booksDir.path}/$itemId"

    /** This book's name on this phone, for settings that are kept with it: the server's folder and the item. */
    fun bookKey(itemId: Long): String = "${booksDir.name}/$itemId"

    /**
     * The local copy of the item's book, downloading or refreshing it first. [onProgress] reports
     * bytes (total is -1 when the server did not say). @throws IOException @throws ApiException
     */
    suspend fun prepare(
        itemId: Long,
        kind: ItemKind,
        onProgress: (bytes: Long, total: Long) -> Unit = { _, _ -> },
    ): LocalBook {
        // One at a time per item: two callers writing the same partial file would leave a broken book in the cache.
        return preparing.getOrPut(key(itemId)) { Mutex() }.withLock {
            // It is on its way to a reader already. If it does not get there, it is fetched as if it had not been.
            arriving[key(itemId)]?.let { runCatchingIo { it.awaitAll() } }
            prepareLocked(itemId, kind, onProgress)
        }
    }

    private suspend fun runCatchingIo(block: suspend () -> Unit) {
        try {
            block()
        } catch (_: IOException) {
            // The caller goes on without.
        }
    }

    /**
     * An EPUB that is not on this phone, to be read while it is on its way ([ArrivingBook]); [scope] is the reader's. Null
     * for any other book: it has to be fetched as a whole ([prepare]). @throws IOException @throws ApiException
     */
    suspend fun arrive(
        itemId: Long,
        kind: ItemKind,
        scope: CoroutineScope,
    ): LocalBook? {
        val format = kind.toBookFormat()
        if (format != BookFormat.Epub || PhoneIds.isPhone(itemId)) return null
        val listed = recentFiles?.get(itemId)?.also { recentFiles.forget(itemId) } ?: guarded { api.itemFiles(itemId) }
        val file = listed.firstOrNull { !it.missing } ?: throw NoReadableFileException()
        if (file.size <= 0) return null
        val target = cacheFile(itemId, file)
        // A name of its own: one that was left a moment ago may still be tidying up behind it.
        val part = File("${target.path}.${System.nanoTime()}$ARRIVING")
        val book =
            withContext(Dispatchers.IO) {
                arrivingFiles += part.name
                // Left behind by a process that ended: with holes nobody knows of any more.
                booksDir.listFiles { f -> f.name.endsWith(ARRIVING) && f.name !in arrivingFiles }?.forEach { it.delete() }
                ArrivingBook(api.transfers(), api.fileUrl(file.id), part, file.size, scope, finish = {
                    done,
                    etag,
                    ->
                    keep(done, target, etag)
                }).also { book ->
                    arriving[key(itemId)] = book
                    // In here: a reader that is left at this moment never gets it, and its file must go all the same.
                    scope.coroutineContext.job.invokeOnCompletion { leave(itemId, book) }
                }
            }
        return LocalBook(target, format, sourceNameOf(file), book)
    }

    /** [LocalBook.arriving] is not needed any more: the book was left, or is fetched another way. */
    fun leave(
        itemId: Long,
        book: ArrivingBook,
    ) {
        arriving.remove(key(itemId), book)
        arrivingFiles -= book.fileName
        book.close()
    }

    /** The server's no to a book that is open: the session is over, or the book is not this user's any more. */
    suspend fun refused(
        itemId: Long,
        why: ApiException,
    ) {
        if (why.isUnauthorized) onUnauthorized()
        if (why.status == 404 || why.status == 403) forget(itemId)
    }

    /** A book that has arrived becomes one of the cache. */
    private suspend fun keep(
        part: File,
        target: File,
        etag: String,
    ): File =
        withContext(Dispatchers.IO) {
            if (!signedIn()) {
                // Signing out has cleared the cache already: the next user must not be served this account's book.
                part.delete()
                throw NoReadableFileException()
            }
            if (!part.renameTo(target)) {
                part.copyTo(target, overwrite = true)
                part.delete()
            }
            File(target.path + ".etag").writeText(etag)
            target.setLastModified(System.currentTimeMillis())
            trim(keep = target)
            BookCache.changed()
            target
        }

    /** The copy of the book already on this phone (downloaded, or cached from an earlier read), or null. */
    suspend fun localCopy(
        itemId: Long,
        kind: ItemKind,
    ): LocalBook? {
        val format = kind.toBookFormat() ?: return null
        downloads?.bookFile(itemId)?.let { return LocalBook(it.file, format, it.sourceName) }
        return cachedCopy(itemId, format)
    }

    private suspend fun prepareLocked(
        itemId: Long,
        kind: ItemKind,
        onProgress: (bytes: Long, total: Long) -> Unit,
    ): LocalBook {
        val format = kind.toBookFormat() ?: throw IOException("This is not a book the reader opens.")
        // A downloaded book is the book: it opens at once, with or without a server (the downloads check it for changes).
        downloads?.bookFile(itemId)?.let { return LocalBook(it.file, format, it.sourceName) }
        // A book from the phone (ADR 0024) is only on the phone.
        if (PhoneIds.isPhone(itemId)) throw NoReadableFileException()
        val told = recentFiles?.get(itemId)?.firstOrNull { !it.missing }
        if (told != null) {
            // Only for one opening: what is checked again later is asked for again.
            recentFiles.forget(itemId)
            try {
                return fetch(itemId, format, told, onProgress)
            } catch (e: ApiException) {
                if (e.status != 404) throw e
                // Another file by now: the server says which.
            }
        }
        val file =
            try {
                guarded { api.itemFiles(itemId) }.firstOrNull { !it.missing } ?: throw NoReadableFileException()
            } catch (e: IOException) {
                if (e is NoReadableFileException) throw e
                // The server is unreachable: a copy from an earlier read is better than nothing.
                return cachedCopy(itemId, format) ?: throw e
            }
        return fetch(itemId, format, file, onProgress)
    }

    /** The copy of [file] in the cache, downloaded unless it is there and still what the server has. */
    private suspend fun fetch(
        itemId: Long,
        format: BookFormat,
        file: FileDto,
        onProgress: (bytes: Long, total: Long) -> Unit,
    ): LocalBook {
        val target = cacheFile(itemId, file)
        val etagFile = File(target.path + ".etag")
        val known = if (target.isFile && target.length() == file.size) etagFile.takeIf { it.isFile }?.readText()?.trim() else null
        try {
            val download = guarded { api.downloadFile(file.id, target, ifNoneMatch = known, onProgress = onProgress) }
            if (!signedIn()) {
                // Signing out has cleared the cache already: the next user must not be served this account's book.
                withContext(Dispatchers.IO) { target.delete() }
                throw NoReadableFileException()
            }
            if (!download.notModified) {
                withContext(Dispatchers.IO) {
                    if (download.etag != null) etagFile.writeText(download.etag) else etagFile.delete()
                }
            }
        } catch (e: NoReadableFileException) {
            throw e
        } catch (e: IOException) {
            if (target.isFile) return LocalBook(target, format, sourceNameOf(file)) // the copy we have will do
            throw e
        }
        withContext(Dispatchers.IO) {
            target.setLastModified(System.currentTimeMillis())
            trim(keep = target)
        }
        BookCache.changed()
        return LocalBook(target, format, sourceNameOf(file))
    }

    /**
     * The copy of the item's book that is on the device already (downloaded, or kept from reading it), or null: it
     * opens at once, without asking the server anything.
     */
    suspend fun onDevice(
        itemId: Long,
        kind: ItemKind,
    ): LocalBook? {
        val format = kind.toBookFormat() ?: return null
        return downloads?.bookFile(itemId)?.let { LocalBook(it.file, format, it.sourceName) } ?: cachedCopy(itemId, format)
    }

    /**
     * After a book opened from the cache: fetches a changed file for the next time, and drops the copy when the
     * server says the book is not this user's any more. Silent otherwise.
     */
    suspend fun revalidate(
        itemId: Long,
        kind: ItemKind,
    ) {
        if (downloads?.bookFile(itemId) != null) return // the downloads check their own files
        try {
            prepare(itemId, kind)
        } catch (e: ApiException) {
            if (e.status == 404 || e.status == 403) forget(itemId)
        } catch (_: IOException) {
            // the copy we have will do
        } catch (_: BadResponseException) {
            // likewise
        }
    }

    private suspend fun forget(itemId: Long) =
        withContext(Dispatchers.IO) {
            booksDir.listFiles { f -> f.name.startsWith("$itemId-") }?.forEach { it.delete() }
            BookCache.changed()
        }

    /** The position stored on this device, at once. One up to [since] does not count: it is of an earlier reading. */
    suspend fun localPosition(
        itemId: Long,
        format: BookFormat,
        since: Long = 0,
    ): BookPosition? = progress?.local(itemId)?.usable(format, since)

    private fun ProgressInfoDto.usable(
        format: BookFormat,
        since: Long,
    ): BookPosition? = if (since > 0 && updatedAt <= since) null else BookPosition.fromJson(locator)?.takeIf { it.isFor(format) }

    /** Reading begins from the stored row (see [ProgressStore.startReading]). */
    suspend fun startReading(itemId: Long): ProgressInfoDto? = progress?.startReading(itemId)

    /** Another device's later position, waiting until the server can be asked (see [ProgressStore.movedElsewhere]). */
    suspend fun movedElsewhere(
        itemId: Long,
        start: ProgressInfoDto?,
    ): ProgressInfoDto? =
        if (progress != null) {
            progress.movedElsewhere(itemId, start)
        } else {
            runCatching { api.progress(itemId) }
                .onFailure { if (it is CancellationException) throw it }
                .getOrNull()
                ?.takeIf { start == null || it.updatedAt > start.updatedAt }
        }

    suspend fun unsent(itemId: Long): Boolean = progress?.unsent(itemId) == true

    suspend fun answer(
        theirs: ProgressInfoDto,
        jump: Boolean,
    ) {
        progress?.answer(theirs, jump)
    }

    /** The saved position, if it is one this kind of book can use, and of after [since]. @throws IOException @throws ApiException */
    suspend fun position(
        itemId: Long,
        format: BookFormat,
        since: Long = 0,
    ): BookPosition? = progressOf(itemId)?.usable(format, since)

    private suspend fun progressOf(itemId: Long): ProgressInfoDto? = guarded {
        if (progress !=
            null
        ) {
            progress.get(itemId)
        } else {
            api.progress(itemId)
        }
    }

    /** Percent read (0 to 100) of an item, or null when not started. @throws IOException @throws ApiException */
    suspend fun percent(itemId: Long): Double? = progressOf(itemId)?.percent

    /**
     * Saves a position. [notBefore] is the `updated_at` of a newer position the user chose to
     * overwrite: the write is dated at least that, so it wins.
     */
    suspend fun save(
        itemId: Long,
        position: BookPosition,
        notBefore: Long = 0,
    ): SaveOutcome =
        outcome {
            val request = request(position, notBefore)
            if (progress != null) progress.put(itemId, request) else api.putProgress(itemId, request)
        }

    /** [save] for the positions of a reader who reads on: on the phone at once, at the server a little later (ADR 0032). */
    suspend fun keep(
        itemId: Long,
        position: BookPosition,
    ): SaveOutcome =
        outcome {
            val request = request(position)
            if (progress != null) progress.keep(itemId, request) else api.putProgress(itemId, request)
        }

    /** The reader paused or closed: sends what [keep] held back, if anything. */
    suspend fun settle(itemId: Long): SaveOutcome = outcome { progress?.settle(itemId) }

    private fun request(
        position: BookPosition,
        notBefore: Long = 0,
    ) = PutProgressRequestDto(position.toJson(), position.percent, maxOf(clock(), notBefore))

    private suspend fun outcome(save: suspend () -> PutProgressResult?): SaveOutcome =
        try {
            when (val result = guarded(save)) {
                null, is PutProgressResult.Saved -> SaveOutcome.Saved
                is PutProgressResult.Stale -> SaveOutcome.Newer(result.current)
            }
        } catch (e: IOException) {
            SaveOutcome.Failed(e)
        } catch (e: ApiException) {
            SaveOutcome.Failed(e)
        }

    /** The name of the device that wrote a position, if the server still lists it. */
    suspend fun deviceName(deviceId: Long?): String? {
        if (deviceId == null) return null
        return try {
            guarded { api.devices() }.firstOrNull { it.id == deviceId }?.name
        } catch (_: IOException) {
            null
        } catch (_: ApiException) {
            null
        } catch (_: BadResponseException) {
            null // the question is asked without the name
        }
    }

    private suspend fun <T> guarded(block: suspend () -> T): T =
        try {
            block()
        } catch (e: ApiException) {
            if (e.isUnauthorized && e.code != "invalid_credentials") onUnauthorized()
            throw e
        }

    private fun cacheFile(
        itemId: Long,
        file: FileDto,
    ): File {
        val extension = sourceNameOf(
            file,
        ).substringAfter('.', "bin").lowercase().filter { it.isLetterOrDigit() || it == '.' }.ifEmpty { "bin" }
        return File(booksDir, "$itemId-${file.id}-${file.size}.$extension")
    }

    private fun sourceNameOf(file: FileDto): String = file.path.substringAfterLast('/')

    private suspend fun cachedCopy(
        itemId: Long,
        format: BookFormat,
    ): LocalBook? =
        withContext(Dispatchers.IO) {
            booksDir
                // One the phone lost power over can be left empty: that is no copy.
                .listFiles { f ->
                    f.name.startsWith("$itemId-") && !f.name.endsWith(".etag") && !f.name.endsWith(".part") && f.length() > 0
                }?.maxByOrNull { it.lastModified() }
                ?.let { LocalBook(it, format, "book." + it.name.substringAfter('.')) }
        }

    /** Keeps the [maxCachedBooks] most recently opened books (and never [keep]). */
    private fun trim(keep: File) {
        val books =
            booksDir
                .listFiles { f -> f.isFile && !f.name.endsWith(".etag") && !f.name.endsWith(".part") }
                ?.sortedByDescending { it.lastModified() }
                .orEmpty()
        for (old in books.filter { it != keep }.drop(maxOf(0, maxCachedBooks - 1))) {
            old.delete()
            File(old.path + ".etag").delete()
        }
    }
}
