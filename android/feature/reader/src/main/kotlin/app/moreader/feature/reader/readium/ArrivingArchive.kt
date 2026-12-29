package app.moreader.feature.reader.readium

import app.moreader.feature.reader.ArrivingFile
import app.moreader.feature.reader.Span
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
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
 * of the file. Null when the zip is not a plain one (longer than 4 GB, something in front of it, a directory that contradicts itself): then nothing may be read
 * before all of it is there.
 */
internal object ZipIndex {
    /** The end record, and the longest comment that may follow it. */
    private const val END_BYTES = 22
    const val TAIL_BYTES = END_BYTES + 0xFFFF

    private const val END_MAGIC = 0x06054b50
    private const val ENTRY_MAGIC = 0x02014b50
    private const val ENTRY_BYTES = 46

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
            val tailFrom = maxOf(0, size - TAIL_BYTES)
            arriving.await(Span(tailFrom, size))
            arriving.withFile { RandomAccessFile(it, "r") }.use { file ->
                val tail = file.bytes(tailFrom, size)
                val at = endOf(tail) ?: return@use null
                val end = tailFrom + at
                val count = tail.getShort(at + 10).toInt() and 0xFFFF
                val length = tail.getInt(at + 12).toLong() and 0xFFFFFFFFL
                val offset = tail.getInt(at + 16).toLong() and 0xFFFFFFFFL
                // The numbers a zip64 has here, or bytes in front of the zip that its own offsets do not know of.
                if (count == 0xFFFF || offset + length != end) return@use null
                arriving.await(Span(offset, end))
                entries(file.bytes(offset, end), count, directory = offset)
            }
        }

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
        val starts = ArrayList<Pair<String, Long>>(count)
        var at = 0
        repeat(count) {
            if (at + ENTRY_BYTES > records.limit() || records.getInt(at) != ENTRY_MAGIC) return null
            val name = records.getShort(at + 28).toInt() and 0xFFFF
            val extra = records.getShort(at + 30).toInt() and 0xFFFF
            val comment = records.getShort(at + 32).toInt() and 0xFFFF
            val start = records.getInt(at + 42).toLong() and 0xFFFFFFFFL
            if (at + ENTRY_BYTES + name > records.limit() || start >= directory) return null
            starts += String(records.array(), at + ENTRY_BYTES, name, Charsets.UTF_8) to start
            at += ENTRY_BYTES + name + extra + comment
        }
        val order = starts.map { it.second }.distinct().sorted()
        val next = order.zip(order.drop(1) + directory).toMap()
        // Two entries of one name: which of them is meant is the archive's business, not ours.
        if (starts.distinctBy { it.first }.size != starts.size) return null
        return starts.associate { (name, start) -> name to Span(start, next.getValue(start)) }
    }
}

/** What an EPUB is surely opened with, asked for at once: one after the other it would be as many round trips. */
object EpubAhead {
    /** `mimetype` and `container.xml` come first in an EPUB, often with the package file. */
    private const val HEAD_BYTES = 64L * 1024

    /** Style sheets, contents and fonts: more than this is not what one page needs. */
    private const val MOST_BYTES = 1536L * 1024
    private const val NOT_NEEDED = 9
    private val NAVIGATION = Regex("nav|toc|contents")
    private val FONTS = listOf(".ttf", ".otf", ".woff", ".woff2")

    internal fun head(arriving: ArrivingFile) = Span(0, minOf(HEAD_BYTES, arriving.size))

    /**
     * Returns when it is known where everything is, with what the first page needs on its way. [first] is the file in the
     * EPUB the reader will open at, if there is one; it is waited for only when the directory is here. @throws IOException
     */
    suspend fun prepare(
        arriving: ArrivingFile,
        first: suspend () -> String?,
    ) {
        arriving.request(listOf(head(arriving), Span(maxOf(0, arriving.size - ZipIndex.TAIL_BYTES), arriving.size)))
        val index = ZipIndex.read(arriving) ?: return // whoever opens it waits for all of it
        arriving.request(wanted(index, first()))
    }

    internal fun wanted(
        index: Map<String, Span>,
        first: String?,
    ): List<Span> {
        var room = MOST_BYTES
        val spans = mutableListOf<Span>()
        first?.let(index::get)?.let { spans += it }
        for ((name, span) in index.entries.filter { rank(it.key) < NOT_NEEDED }.sortedBy { rank(it.key) }) {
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

    private suspend fun arrived(span: Span?) =
        supervisorScope {
            val coming = async { if (span == null) arriving.awaitAll() else arriving.await(span) }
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
