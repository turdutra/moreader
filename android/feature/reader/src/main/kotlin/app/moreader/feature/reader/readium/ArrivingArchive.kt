package app.moreader.feature.reader.readium

import app.moreader.feature.reader.ArrivingFile
import app.moreader.feature.reader.Span
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.selects.select
import kotlinx.coroutines.supervisorScope
import kotlinx.coroutines.withContext
import org.readium.r2.shared.util.AbsoluteUrl
import org.readium.r2.shared.util.RelativeUrl
import org.readium.r2.shared.util.Try
import org.readium.r2.shared.util.Url
import org.readium.r2.shared.util.archive.ArchiveOpener
import org.readium.r2.shared.util.asset.ContainerAsset
import org.readium.r2.shared.util.data.Container
import org.readium.r2.shared.util.data.ReadError
import org.readium.r2.shared.util.data.ReadTry
import org.readium.r2.shared.util.data.Readable
import org.readium.r2.shared.util.file.FileSystemError
import org.readium.r2.shared.util.format.Format
import org.readium.r2.shared.util.resource.Resource
import java.io.IOException
import java.io.RandomAccessFile
import java.nio.ByteBuffer
import java.nio.ByteOrder

/**
 * Where the entries of a zip are, each with everything up to where the next one begins, read from the directory at the end
 * of the file. Null when the zip is not a plain one (longer than 4 GB, something in front of it, entries that overlap, a
 * directory that contradicts itself or is out of all proportion): then nothing may be read before all of it is there.
 */
internal object ZipIndex {
    private const val END_BYTES = 22

    /** The end record and the directory of a book of up to some 200 files. */
    const val TAIL_BYTES = 16L * 1024

    /** The end record with the longest comment that may follow it. */
    private const val LONGEST_TAIL_BYTES = END_BYTES + 0xFFFFL

    private const val END_MAGIC = 0x06054b50
    private const val ENTRY_MAGIC = 0x02014b50
    private const val ENTRY_BYTES = 46

    /** In front of an entry's bytes, before its name. */
    private const val HEADER_BYTES = 30

    /** It is held in memory: the directory of 10,000 files takes about 1 MB. */
    private const val LONGEST_DIRECTORY_BYTES = 8L * 1024 * 1024

    /** Reads the directory, waiting for the parts of the file it is in. @throws IOException */
    suspend fun read(arriving: ArrivingFile): Map<String, Span>? =
        try {
            directory(arriving)
        } catch (e: CancellationException) {
            throw e
        } catch (_: RuntimeException) {
            null // numbers that lead out of the file
        }

    private suspend fun directory(arriving: ArrivingFile): Map<String, Span>? =
        withContext(Dispatchers.IO) {
            val size = arriving.size
            arriving.await(tail(arriving))
            arriving.withFile { RandomAccessFile(it, "r") }.use { file ->
                var tail = file.bytes(tail(arriving).from, size)
                var at = endOf(tail)
                if (at == null) {
                    val longest = tail(arriving, LONGEST_TAIL_BYTES)
                    arriving.await(longest)
                    tail = file.bytes(longest.from, size)
                    at = endOf(tail) ?: return@use null
                }
                val end = size - tail.limit() + at
                val count = tail.getShort(at + 10).toInt() and 0xFFFF
                val length = tail.getInt(at + 12).toLong() and 0xFFFFFFFFL
                val offset = tail.getInt(at + 16).toLong() and 0xFFFFFFFFL
                // The numbers a zip64 has here, or bytes in front of the zip that its own offsets do not know of.
                if (count == 0xFFFF || offset + length != end || length > LONGEST_DIRECTORY_BYTES) return@use null
                arriving.await(Span(offset, end))
                entries(file.bytes(offset, end), count, directory = offset)
            }
        }

    fun tail(
        arriving: ArrivingFile,
        bytes: Long = TAIL_BYTES,
    ) = Span(maxOf(0, arriving.size - bytes), arriving.size)

    private fun RandomAccessFile.bytes(
        from: Long,
        until: Long,
    ): ByteBuffer {
        val bytes = ByteArray((until - from).toInt())
        seek(from)
        readFully(bytes)
        return ByteBuffer.wrap(bytes).order(ByteOrder.LITTLE_ENDIAN)
    }

    private fun endOf(tail: ByteBuffer): Int? =
        (tail.limit() - END_BYTES downTo 0).firstOrNull {
            tail.getInt(it) == END_MAGIC && it + END_BYTES + (tail.getShort(it + 20).toInt() and 0xFFFF) == tail.limit()
        }

    private fun entries(
        records: ByteBuffer,
        count: Int,
        directory: Long,
    ): Map<String, Span>? {
        val starts = ArrayList<Pair<String, Long>>()
        // Where the bytes of an entry end at the earliest, by where it starts.
        val ends = HashMap<Long, Long>()
        var at = 0
        repeat(count) {
            if (at + ENTRY_BYTES > records.limit() || records.getInt(at) != ENTRY_MAGIC) return null
            val packed = records.getInt(at + 20).toLong() and 0xFFFFFFFFL
            val name = records.getShort(at + 28).toInt() and 0xFFFF
            val extra = records.getShort(at + 30).toInt() and 0xFFFF
            val comment = records.getShort(at + 32).toInt() and 0xFFFF
            val start = records.getInt(at + 42).toLong() and 0xFFFFFFFFL
            if (at + ENTRY_BYTES + name > records.limit() || start >= directory) return null
            starts += String(records.array(), at + ENTRY_BYTES, name, Charsets.UTF_8) to start
            ends.merge(start, start + HEADER_BYTES + name + packed) { a, b -> maxOf(a, b) }
            at += ENTRY_BYTES + name + extra + comment
        }
        // More of them than were counted: whoever opens the archive may find those too.
        if (at != records.limit()) return null
        val order = starts.map { it.second }.distinct().sorted()
        val next = order.zip(order.drop(1) + directory).toMap()
        // An entry that goes on where another one begins would be read before its last bytes are there.
        if (ends.any { (start, until) -> until > next.getValue(start) }) return null
        // Two entries of one name: which of them is meant is the archive's business, not ours.
        if (starts.distinctBy { it.first }.size != starts.size) return null
        return starts.associate { (name, start) -> name to Span(start, next.getValue(start)) }
    }
}

/** What an EPUB is surely opened with, asked for at once: one after the other it would be as many round trips. */
object EpubAhead {
    /**
     * `mimetype` and `container.xml`, often with the package file. Together with the tail no more than a server sends in its
     * first two bursts: TCP begins with some 12 KB and doubles that with every round trip, so 128 KB here took two more.
     */
    private const val HEAD_BYTES = 16L * 1024

    /** Where a book that was not read yet opens: its cover and title page are near the beginning. */
    private const val COVER_BYTES = 64L * 1024

    /** Style sheets, contents and fonts: more than this is not what one page needs. */
    private const val MOST_BYTES = 1536L * 1024
    private const val MOST_FILES = 64
    private const val NOT_NEEDED = 9
    private val NAVIGATION = Regex("nav|toc|contents")
    private val FONTS = listOf(".ttf", ".otf", ".woff", ".woff2")

    internal fun head(
        arriving: ArrivingFile,
        bytes: Long = HEAD_BYTES,
    ) = Span(0, minOf(bytes, arriving.size))

    /**
     * Returns when it is known where everything is, with what the first page needs on its way. [first] is the file in the
     * EPUB the reader will open at, if there is one; it is waited for only when the directory is here. @throws IOException
     */
    suspend fun prepare(
        arriving: ArrivingFile,
        first: suspend () -> String?,
    ) = coroutineScope {
        arriving.request(listOf(head(arriving), ZipIndex.tail(arriving)))
        // With many files the directory has a second part: what is known by then is asked for beside it, not after it.
        val directory = async { ZipIndex.read(arriving) }
        arriving.await(ZipIndex.tail(arriving))
        val opensAt = first()
        if (opensAt == null) arriving.request(listOf(head(arriving, COVER_BYTES)))
        // Without one, whoever opens it waits for all of it.
        directory.await()?.let { arriving.request(wanted(it, opensAt)) }
        Unit
    }

    internal fun wanted(
        index: Map<String, Span>,
        first: String?,
    ): List<Span> {
        var room = MOST_BYTES
        val spans = mutableListOf<Span>()
        first?.let(index::get)?.let { spans += it }
        for ((name, span) in index.entries.filter { rank(it.key) < NOT_NEEDED }.sortedBy { rank(it.key) }) {
            if (spans.size == MOST_FILES) break
            if (name == first || span.length > room) continue
            spans += span
            room -= span.length
        }
        return spans
    }

    private fun rank(name: String): Int {
        val file = name.substringAfterLast('/').lowercase()
        return when {
            name.startsWith("META-INF/") || file.endsWith(".opf") -> 0
            file.endsWith(".ncx") || (NAVIGATION.containsMatchIn(file) && file.endsWith("html")) -> 1
            file.endsWith(".css") -> 2
            FONTS.any(file::endsWith) -> 3
            else -> NOT_NEEDED
        }
    }
}

/**
 * Opens the zip of a book that is still arriving with [inner], and has everybody who reads one of its entries wait for the
 * bytes of that entry. A zip that [ZipIndex] cannot make out is waited for as a whole.
 */
internal class ArrivingArchiveOpener(
    private val inner: ArchiveOpener,
    private val arriving: ArrivingFile,
) : ArchiveOpener {
    private var index: Map<String, Span>? = null
    private var ready = false

    /** Before anything is read from the file. @throws IOException */
    suspend fun prepare() {
        if (ready) return
        val found = ZipIndex.read(arriving)
        if (found == null) arriving.awaitAll() else arriving.await(EpubAhead.head(arriving))
        index = found
        ready = true
    }

    override suspend fun open(
        format: Format,
        source: Readable,
    ): Try<ContainerAsset, ArchiveOpener.OpenError> =
        try {
            prepare()
            inner.open(format, source).map(::guarded)
        } catch (e: IOException) {
            Try.failure(ArchiveOpener.OpenError.Reading(ReadError.Access(FileSystemError.IO(e))))
        }

    override suspend fun sniffOpen(source: Readable): Try<ContainerAsset, ArchiveOpener.SniffOpenError> =
        try {
            prepare()
            inner.sniffOpen(source).map(::guarded)
        } catch (e: IOException) {
            Try.failure(ArchiveOpener.SniffOpenError.Reading(ReadError.Access(FileSystemError.IO(e))))
        }

    private fun guarded(asset: ContainerAsset) = ContainerAsset(asset.format, ArrivingContainer(asset.container, arriving, index))
}

/** The entries of [inner], each of which is read only when its bytes have arrived. */
private class ArrivingContainer(
    private val inner: Container<Resource>,
    private val arriving: ArrivingFile,
    private val index: Map<String, Span>?,
) : Container<Resource> {
    private val closed = CompletableDeferred<Unit>()

    override val sourceUrl: AbsoluteUrl? get() = inner.sourceUrl
    override val entries: Set<Url> get() = inner.entries

    override fun get(url: Url): Resource? {
        val span = (url as? RelativeUrl)?.path?.let { index?.get(it) }
        return inner[url]?.let { Entry(it, span) }
    }

    /** Who still waits is let go: the threads that draw web pages wait here, and there are few of them. */
    override fun close() {
        closed.complete(Unit)
        inner.close()
    }

    /**
     * For an entry that is not in [index] all bytes are waited for. Not [ArrivingFile.awaitAll], which returns when the book is
     * where it stays: while the archive is being recognised nobody can move it.
     */
    private suspend fun arrived(span: Span?) =
        supervisorScope {
            val coming = async { arriving.await(span ?: Span(0, arriving.size)) }
            select {
                coming.onAwait {}
                closed.onAwait {
                    coming.cancel()
                    throw IOException("the book was closed")
                }
            }
        }

    private inner class Entry(
        private val resource: Resource,
        private val span: Span?,
    ) : Resource by resource {
        override suspend fun read(range: LongRange?): ReadTry<ByteArray> {
            try {
                arrived(span)
            } catch (e: IOException) {
                return Try.failure(ReadError.Access(FileSystemError.IO(e)))
            }
            return resource.read(range)
        }
    }
}
