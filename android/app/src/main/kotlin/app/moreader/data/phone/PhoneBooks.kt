package app.moreader.data.phone

import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.pdf.PdfRenderer
import android.os.ParcelFileDescriptor
import android.util.Log
import androidx.room.withTransaction
import app.moreader.audio.AudiobookLoader
import app.moreader.data.api.ContributorDto
import app.moreader.data.api.ItemDetailDto
import app.moreader.data.api.PageInfoDto
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.db.PhoneBookEntity
import app.moreader.data.download.DownloadLayout
import app.moreader.data.download.DownloadManifest
import app.moreader.data.download.LocalBookFile
import app.moreader.data.download.LocalDownloads
import app.moreader.data.download.ManifestFile
import app.moreader.data.model.ContributorRole
import app.moreader.data.model.ItemKind
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.IOException
import java.io.InputStream
import java.util.UUID

/** One file the user picked or another app handed over. */
class ImportSource(
    /** The file name, as far as the other app says. */
    val name: String,
    /** Its size, or null when the other app does not say. */
    val size: Long?,
    val mimeType: String?,
    /** Where it lies, to group the files of one audiobook; null when unknown. */
    val folder: String?,
    val open: () -> InputStream,
)

/** The server (the app's row of it) and the user a book was added under. */
data class PhoneOwner(
    val serverId: Long,
    val userId: Long,
)

/** Who added it, or null when nobody was signed in. */
val PhoneBookEntity.owner: PhoneOwner?
    get() = if (ownerServerId == 0L) null else PhoneOwner(ownerServerId, ownerUserId)

/** How far the copy is. [total] is 0 when the sizes are not all known. */
data class ImportProgress(
    val name: String,
    /** 1-based. */
    val index: Int,
    val count: Int,
    val bytes: Long,
    val total: Long,
)

enum class ImportProblem {
    /** Not a format the app opens. */
    Unsupported,

    /** Broken, or it could not be read from the other app. */
    Unreadable,

    /** DRM. */
    Protected,

    /** It would pass the storage limit. */
    OverLimit,

    NoSpace,
}

data class ImportFailure(
    val name: String,
    val problem: ImportProblem,
)

data class ImportSummary(
    val added: List<PhoneBookEntity> = emptyList(),
    /** Files that are on the phone already. */
    val duplicates: Int = 0,
    val failures: List<ImportFailure> = emptyList(),
)

/**
 * The books added from this phone (ADR 0024): the copies under `filesDir/phone/<id>/`, laid out as a download is
 * (with a `manifest.json`), so the readers and the player open them as they open a download ([LocalDownloads], by the
 * negative item id). Nothing here talks to a server; linking a book to one is [PhoneLinker].
 */
class PhoneBooks(
    private val filesDir: File,
    private val db: MoreaderDatabase,
    private val audioTags: AudioTagReader,
    private val isOpen: (Long) -> Boolean = { false },
    private val usableSpace: (File) -> Long = { it.usableSpace },
    private val clock: () -> Long = System::currentTimeMillis,
    private val pdfCover: (File) -> ByteArray? = ::renderFirstPage,
) : LocalDownloads {
    private val dao = db.phone()

    /** One import at a time: it owns the staging directory and the space it counted. */
    private val importing = Mutex()

    /** Rows and directories go together, or are looked at together. */
    private val tidying = Mutex()

    private val root get() = File(filesDir, ROOT)

    fun dirOf(itemId: Long): File = File(root, PhoneIds.rowId(itemId).toString())

    fun observe(): Flow<List<PhoneBookEntity>> = dao.observeAll()

    fun observe(itemId: Long): Flow<PhoneBookEntity?> = dao.observe(PhoneIds.rowId(itemId))

    /** A link has made the download of [serverItemId] of [serverId] from this book: the server's book is shown, not both. */
    suspend fun setLinked(
        itemId: Long,
        serverId: Long,
        serverItemId: Long,
    ) = dao.setLinked(PhoneIds.rowId(itemId), serverId, serverItemId)

    suspend fun all(): List<PhoneBookEntity> = dao.all()

    suspend fun get(itemId: Long): PhoneBookEntity? = if (PhoneIds.isPhone(itemId)) dao.get(PhoneIds.rowId(itemId)) else null

    suspend fun usedBytes(): Long = dao.usedBytes()

    fun coverFile(itemId: Long): File? = File(dirOf(itemId), DownloadLayout.COVER).takeIf { it.isFile && it.length() > 0 }

    // ---- what the readers ask ----

    override suspend fun directory(itemId: Long): File? {
        get(itemId) ?: return null
        val dir = dirOf(itemId)
        return withContext(Dispatchers.IO) { dir.takeIf { File(it, DownloadLayout.MANIFEST).isFile } }
    }

    override suspend fun manifest(itemId: Long): DownloadManifest? {
        val dir = directory(itemId) ?: return null
        return withContext(Dispatchers.IO) { DownloadManifest.read(dir) }
    }

    override suspend fun bookFile(itemId: Long): LocalBookFile? {
        val manifest = manifest(itemId) ?: return null
        val file = manifest.files.firstOrNull() ?: return null
        val onDisk = File(dirOf(itemId), file.name)
        return if (onDisk.isFile) LocalBookFile(onDisk, file.path) else null
    }

    // ---- changing ----

    suspend fun markOpened(itemId: Long) = dao.setOpened(PhoneIds.rowId(itemId), clock())

    suspend fun setFinished(
        itemId: Long,
        finished: Boolean,
    ) = dao.setFinished(PhoneIds.rowId(itemId), finished, if (finished) clock() else 0)

    suspend fun setCheckServer(
        itemId: Long,
        value: Boolean,
    ) = dao.setCheckServer(PhoneIds.rowId(itemId), value)

    suspend fun keep(itemId: Long) = dao.setRemoveWhenClosed(PhoneIds.rowId(itemId), false)

    /**
     * Removes the copy with its position, highlights and bookmarks (there is nowhere else they are). One that is open in
     * a reader or the player goes when it is closed ([removePending]).
     */
    suspend fun delete(itemId: Long) =
        withContext(NonCancellable) {
            if (isOpen(itemId)) dao.setRemoveWhenClosed(PhoneIds.rowId(itemId), true) else erase(itemId)
        }

    suspend fun removePending() =
        withContext(NonCancellable) {
            for (row in dao.all().filter { it.removeWhenClosed && !isOpen(PhoneIds.itemId(it.id)) }) erase(PhoneIds.itemId(row.id))
            sweep()
        }

    /** What an [erase] that was cut short left. */
    private suspend fun sweep() {
        recover()
        withContext(Dispatchers.IO) { tidying.withLock { unlisted().forEach { it.deleteRecursively() } } }
    }

    /** The directories without a row. They are listed before the rows: a directory is only made once its row exists. */
    private suspend fun unlisted(): List<File> {
        val dirs = root.listFiles { f -> f.isDirectory && f.name.toLongOrNull() != null }.orEmpty()
        val rows = dao.all().map { it.id }.toSet()
        return dirs.filter { it.name.toLong() !in rows }
    }

    /**
     * Books that are here with all their files but are not in the database: Android throws a database away when it finds
     * it damaged, and these files are the only copy moreader has. They are listed again; what was read and marked in
     * them was in the database. An erased book is not among them, its directory says so ([erase]).
     */
    suspend fun recover() =
        withContext(Dispatchers.IO) {
            tidying.withLock {
                for (dir in unlisted()) if (!File(dir, ERASED).exists()) recovered(dir)?.let { dao.insert(it) }
            }
        }

    private fun recovered(dir: File): PhoneBookEntity? {
        val id = dir.name.toLong()
        val manifest = DownloadManifest.read(dir)?.takeIf { it.itemId == PhoneIds.itemId(id) } ?: return null
        val item = manifest.item ?: return null
        val pages = manifest.pages.map { File(dir, DownloadLayout.pageName(it.index)) }
        val whole =
            (pages.isNotEmpty() || manifest.files.isNotEmpty()) && pages.all { it.length() > 0 } &&
                manifest.files.all { File(dir, it.name).length() == it.size }
        if (!whole) return null
        return PhoneBookEntity(
            id = id,
            kind = manifest.kind,
            title = item.workTitle,
            author = item.authors.joinToString(", ") { it.name },
            bytes = DownloadLayout.sizeOf(dir) - File(dir, DownloadLayout.MANIFEST).length(),
            // A comic is only its pages here: the archive the fingerprint was of is not kept.
            fingerprints = manifest.files.joinToString("\n") { Fingerprint.of(File(dir, it.name), it.path) },
            addedAt = manifest.savedAt,
        )
    }

    /** Everything (sign-out, when the user asks for it). */
    suspend fun deleteAll() =
        withContext(NonCancellable) {
            for (row in dao.all()) erase(PhoneIds.itemId(row.id))
        }

    /**
     * The row with what was read and marked, at once, then the files: cut short in between, only files are left, which
     * [removePending] and the next import sweep up.
     */
    suspend fun erase(itemId: Long) =
        tidying.withLock {
            val dir = dirOf(itemId)
            // Said before the row goes: without it, a book without a row is taken for a lost one ([recover]).
            withContext(Dispatchers.IO) { if (dir.isDirectory) runCatching { File(dir, ERASED).createNewFile() } }
            db.withTransaction {
                dao.deleteProgress(PhoneIds.SERVER_ID, itemId)
                dao.deleteAnnotations(PhoneIds.SERVER_ID, itemId)
                dao.deleteClippings(PhoneIds.SERVER_ID, itemId)
                dao.delete(PhoneIds.rowId(itemId))
            }
            withContext(Dispatchers.IO) { dir.deleteRecursively() }
        }

    // ---- importing ----

    private class Staged(
        val source: ImportSource,
        val file: File,
        val format: PhoneFormat,
        val tags: AudioTags?,
    )

    private class Refused(
        val problem: ImportProblem,
    ) : IOException()

    /** The room an import may still use: the storage limit and the free space of the device. */
    private inner class Budget(
        private val limit: Long,
        private var used: Long,
    ) {
        /**
         * @param bytes what is about to be taken on top of what was [take]n
         * @param unwritten how much of it is not on disk yet
         * @throws Refused when it does not fit
         */
        fun check(
            bytes: Long,
            unwritten: Long = bytes,
        ) {
            if (limit > 0 && used + bytes > limit) throw Refused(ImportProblem.OverLimit)
            if (unwritten + MIN_FREE_BYTES > usableSpace(filesDir)) throw Refused(ImportProblem.NoSpace)
        }

        fun take(bytes: Long) {
            used += bytes
        }

        fun release(bytes: Long) {
            used -= bytes
        }
    }

    /**
     * Copies [sources] into the app and catalogues them. Audio files that belong together (same album, else same folder,
     * else the same name but for the numbers) make one audiobook. Cancelling the coroutine stops the copy and leaves
     * nothing half done behind.
     *
     * @param limitBytes the storage limit (0 = none), which [otherBytes] (the downloads) count against too
     * @param checkServer whether the new books are to be looked up on the server, which also needs an [owner]
     * @param owner who is signed in now
     */
    suspend fun import(
        sources: List<ImportSource>,
        limitBytes: Long,
        otherBytes: Long,
        checkServer: Boolean,
        owner: PhoneOwner? = null,
        onProgress: (ImportProgress) -> Unit = {},
    ): ImportSummary =
        importing.withLock {
            withContext(Dispatchers.IO) {
                filesDir.mkdirs()
                // What an earlier import that was killed left behind.
                root.listFiles { f -> f.name.startsWith(STAGING) }?.forEach { it.deleteRecursively() }
                sweep()
                val staging = File(root, STAGING + UUID.randomUUID())
                staging.mkdirs()
                try {
                    val budget = Budget(limitBytes, dao.usedBytes() + otherBytes)
                    Import(staging, budget, checkServer && owner != null, owner).run(sources, onProgress)
                } finally {
                    staging.deleteRecursively()
                }
            }
        }

    private inner class Import(
        val staging: File,
        val budget: Budget,
        val checkServer: Boolean,
        val owner: PhoneOwner?,
    ) {
        private val added = mutableListOf<PhoneBookEntity>()
        private var duplicates = 0
        private val failures = mutableListOf<ImportFailure>()

        suspend fun run(
            sources: List<ImportSource>,
            onProgress: (ImportProgress) -> Unit,
        ): ImportSummary {
            val total = if (sources.all { it.size != null }) sources.sumOf { it.size!! } else 0L
            var copied = 0L
            val staged = mutableListOf<Staged>()
            var full: ImportProblem? = null
            for ((index, source) in sources.withIndex()) {
                val name = source.name
                if (full != null) {
                    failures += ImportFailure(name, full)
                    continue
                }
                val part = File(staging, "$index")
                try {
                    val size =
                        copy(source, part) { bytes ->
                            onProgress(ImportProgress(name, index + 1, sources.size, copied + bytes, total))
                        }
                    copied += size
                    val format = PhoneFormat.detect(name, source.mimeType, part) ?: throw Refused(ImportProblem.Unsupported)
                    val file = if (format.kind == ItemKind.Audio) named(part, format) else part
                    val tags = if (format.kind == ItemKind.Audio) audioTags.read(file) else null
                    staged += Staged(source, file, format, tags).withoutRepeatedCover()
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    val problem = problemOf(e)
                    if (problem == ImportProblem.OverLimit || problem == ImportProblem.NoSpace) full = problem
                    failures += ImportFailure(name, problem)
                    staging.listFiles { f -> f.name == "$index" || f.name.startsWith("$index.") }?.forEach(::drop)
                } catch (_: OutOfMemoryError) {
                    // A file that needs more memory than there is: the app goes on.
                    failures += ImportFailure(name, ImportProblem.Unreadable)
                    staging.listFiles { f -> f.name == "$index" || f.name.startsWith("$index.") }?.forEach(::drop)
                }
            }
            val (audio, others) = staged.partition { it.format.kind == ItemKind.Audio }
            for (group in others.map { listOf(it) } + audio.groupBy(::groupKey).values) {
                currentCoroutineContext().ensureActive()
                try {
                    catalogue(group)
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    Log.w(TAG, "cannot add a book", e)
                    group.forEach { failures += ImportFailure(it.source.name, problemOf(e)) }
                    group.forEach { drop(it.file) }
                } catch (e: OutOfMemoryError) {
                    Log.w(TAG, "cannot add a book", e)
                    group.forEach { failures += ImportFailure(it.source.name, ImportProblem.Unreadable) }
                    group.forEach { drop(it.file) }
                }
            }
            return ImportSummary(added, duplicates, failures)
        }

        /** The retriever picks its extractor by content, but a name with the extension helps it. */
        private fun named(
            part: File,
            format: PhoneFormat,
        ): File {
            val file = File(part.parentFile, "${part.name}.${format.extension}")
            return if (part.renameTo(file)) file else part
        }

        private suspend fun copy(
            source: ImportSource,
            to: File,
            onBytes: (Long) -> Unit,
        ): Long {
            budget.check(source.size ?: 0)
            var done = 0L
            var checked = 0L
            source.open().use { input ->
                to.outputStream().use { out ->
                    val buffer = ByteArray(256 * 1024)
                    while (true) {
                        currentCoroutineContext().ensureActive()
                        val n = input.read(buffer)
                        if (n < 0) break
                        done += n
                        if (done - checked >= CHECK_EVERY) {
                            budget.check(done, done - checked)
                            checked = done
                        }
                        out.write(buffer, 0, n)
                        onBytes(done)
                    }
                }
            }
            budget.check(done, done - checked)
            budget.take(done)
            return done
        }

        private fun problemOf(e: Exception): ImportProblem =
            when (e) {
                is Refused -> e.problem
                is MobiMetadata.Protected -> ImportProblem.Protected
                else -> ImportProblem.Unreadable
            }

        private fun groupKey(staged: Staged): String {
            val album = staged.tags?.album?.lowercase()
            if (album != null) return "album:$album|${staged.tags.albumArtist?.lowercase().orEmpty()}"
            staged.source.folder?.let { return "folder:$it" }
            return "name:" + stem(staged.source.name).lowercase().filterNot(Char::isDigit)
        }

        /** The books that have a cover from one of their files already. */
        private val covered = HashSet<String>()

        /**
         * Most audiobooks carry the same cover in every file, a megabyte or more. A book of three hundred files must not
         * hold it three hundred times in memory: the first is enough.
         */
        private fun Staged.withoutRepeatedCover(): Staged {
            if (tags?.cover == null || covered.add(groupKey(this))) return this
            return Staged(source, file, format, tags.copy(cover = null))
        }

        /** Turns the staged files of one book into its directory and its row. */
        private suspend fun catalogue(group: List<Staged>) {
            val kind = group.first().format.kind
            val ordered =
                group.sortedWith(
                    compareBy<Staged> { it.tags?.track ?: Int.MAX_VALUE }.thenComparator { a, b ->
                        AudiobookLoader.naturalCompare(a.source.name, b.source.name)
                    },
                )
            // The names the server would see: they decide the fingerprint scheme.
            val names = ordered.map { fileName(it.source.name, it.format) }
            val fingerprints = ordered.zip(names).joinToString("\n") { (s, name) -> Fingerprint.of(s.file, name) }
            if (dao.all().any { it.fingerprints == fingerprints }) {
                duplicates += ordered.size
                ordered.forEach { drop(it.file) }
                return
            }
            val book = File(staging, "book-${UUID.randomUUID()}")
            book.mkdirs()
            val first = ordered.first()
            var metadata = BookMetadata()
            var pages = emptyList<PageInfoDto>()
            val files = mutableListOf<ManifestFile>()
            when (kind) {
                ItemKind.Comic -> {
                    // What really comes out of the archive is charged, not what it says is in it.
                    var written = 0L
                    var checked = 0L
                    val comic =
                        ComicArchives.extract(first.file, book) { total ->
                            written = total
                            if (total - checked >= CHECK_EXTRACTED_EVERY) {
                                budget.check(total, total - checked)
                                checked = total
                            }
                        }
                    budget.check(written, written - checked)
                    pages = comic.pages
                    val cover = File(book, DownloadLayout.pageName(0)).takeIf { it.length() < MAX_COVER_BYTES }?.readBytes()
                    metadata = BookMetadata(comic.title, comic.author, cover)
                    drop(first.file)
                    budget.take(written)
                }

                ItemKind.Audio -> {
                    val tags = first.tags!!
                    metadata =
                        BookMetadata(
                            tags.album ?: tags.title.takeIf { ordered.size == 1 },
                            tags.albumArtist ?: tags.artist,
                            ordered.firstNotNullOfOrNull { it.tags?.cover?.takeIf(::looksLikeImage) },
                        )
                }

                else -> {
                    metadata = readMetadata(first)
                }
            }
            if (kind != ItemKind.Comic) {
                ordered.forEachIndexed { index, staged ->
                    val id = index + 1L
                    val path = names[index]
                    val name = DownloadLayout.fileName(id, path)
                    val size = staged.file.length()
                    if (!staged.file.renameTo(File(book, name))) throw IOException("Cannot move the copy.")
                    files +=
                        ManifestFile(
                            fileId = id,
                            path = path,
                            name = name,
                            size = size,
                            contentType = staged.source.mimeType
                                .orEmpty()
                                .ifEmpty { if (kind == ItemKind.Audio) "audio/*" else "" },
                            durationS = staged.tags?.durationS,
                            trackNo = staged.tags?.track?.toLong(),
                        )
                }
            }
            metadata.cover?.let { File(book, DownloadLayout.COVER).writeBytes(it) }
            val title = metadata.title?.trim()?.takeIf { it.isNotEmpty() } ?: stem(first.source.name)
            val author = metadata.author.orEmpty()
            val durations = ordered.mapNotNull { it.tags?.durationS }
            val row =
                PhoneBookEntity(
                    kind = kind.wire,
                    title = title,
                    author = author,
                    bytes = DownloadLayout.sizeOf(book),
                    fingerprints = fingerprints,
                    addedAt = clock(),
                    checkServer = checkServer,
                    ownerServerId = owner?.serverId ?: 0,
                    ownerUserId = owner?.userId ?: 0,
                )
            withContext(NonCancellable) {
                val id = dao.insert(row)
                val itemId = PhoneIds.itemId(id)
                val item =
                    ItemDetailDto(
                        id = itemId,
                        workId = itemId,
                        workTitle = title,
                        authors = if (author.isEmpty()) emptyList() else listOf(ContributorDto(0, author, ContributorRole.Author)),
                        libraryId = 0,
                        kind = kind,
                        filesCount = maxOf(1, files.size).toLong(),
                        missing = false,
                        durationS = durations.takeIf { it.size == ordered.size }?.sum(),
                        pages = pages.size.takeIf { it > 0 }?.toLong(),
                    )
                DownloadManifest(itemId, itemId, kind.wire, item, files = files, pages = pages, savedAt = clock()).write(book)
                val target = dirOf(itemId)
                target.deleteRecursively()
                if (!book.renameTo(target)) {
                    dao.delete(id)
                    throw IOException("Cannot store the book.")
                }
                added += row.copy(id = id)
            }
        }

        private fun drop(file: File) {
            budget.release(file.length())
            file.delete()
        }

        private fun readMetadata(staged: Staged): BookMetadata {
            val file = staged.file
            return when (staged.format.kind) {
                // An EPUB or a zipped FB2 that cannot even be opened as a zip is not a book.
                ItemKind.Epub -> {
                    EpubMetadata.read(file)
                }

                ItemKind.Fb2 -> {
                    val zipped = staged.format.extension != "fb2" || startsWithZip(file)
                    lenient { Fb2Metadata.read(file, zipped) }
                }

                ItemKind.Mobi -> {
                    try {
                        MobiMetadata.read(file)
                    } catch (e: MobiMetadata.Protected) {
                        throw e
                    } catch (e: Exception) {
                        BookMetadata()
                    }
                }

                ItemKind.Pdf -> {
                    lenient { PdfMetadata.read(file) }.copy(cover = lenientCover(file))
                }

                else -> {
                    BookMetadata()
                }
            }
        }

        /** A file whose metadata cannot be read is still a book: its name is the title. */
        private fun lenient(read: () -> BookMetadata): BookMetadata =
            try {
                read()
            } catch (e: Exception) {
                Log.w(TAG, "no metadata", e)
                BookMetadata()
            }

        private fun lenientCover(file: File): ByteArray? =
            try {
                pdfCover(file)
            } catch (e: Exception) {
                Log.w(TAG, "no cover", e)
                null
            }

        private fun startsWithZip(file: File): Boolean = file.inputStream().use { it.read() == 'P'.code && it.read() == 'K'.code }
    }

    companion object {
        private const val ROOT = "phone"
        private const val STAGING = ".import-"
        private const val ERASED = ".erased"
        private const val TAG = "PhoneBooks"
        private const val CHECK_EVERY = 4L * 1024 * 1024
        private const val CHECK_EXTRACTED_EVERY = 1L * 1024 * 1024
        private const val MAX_COVER_BYTES = 12L * 1024 * 1024

        /** Room left on the device after an import. */
        const val MIN_FREE_BYTES = 100L * 1024 * 1024

        /** The name without directories and extension (`.fb2.zip` is one extension). */
        fun stem(name: String): String {
            val base = name.substringAfterLast('/')
            val cut = if (base.lowercase().endsWith(".fb2.zip")) base.dropLast(8) else base.substringBeforeLast('.')
            return cut.ifBlank { base }
        }

        /** The name with an extension that says what the file is, adding one when the other app left it out. */
        fun fileName(
            name: String,
            format: PhoneFormat,
        ): String {
            val base = name.substringAfterLast('/').ifBlank { "book" }
            val known = base.lowercase().endsWith("." + format.extension)
            val extension = base.substringAfterLast('.', "").lowercase()
            val same = known || (format.kind == ItemKind.Mobi && extension in setOf("mobi", "azw", "azw3"))
            return if (same || extension == "fbz") base else "$base.${format.extension}"
        }
    }
}

/** The first page of a PDF as a PNG for the cover. */
private fun renderFirstPage(file: File): ByteArray? =
    ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY).use { descriptor ->
        PdfRenderer(descriptor).use { renderer ->
            if (renderer.pageCount == 0) return null
            renderer.openPage(0).use { page ->
                if (page.width <= 0 || page.height <= 0) return null
                val width = 600
                val height = (width.toLong() * page.height / page.width).toInt().coerceIn(1, 2400)
                val bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
                bitmap.eraseColor(Color.WHITE)
                page.render(bitmap, null, null, PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY)
                val out = ByteArrayOutputStream()
                bitmap.compress(Bitmap.CompressFormat.PNG, 100, out)
                bitmap.recycle()
                out.toByteArray()
            }
        }
    }
