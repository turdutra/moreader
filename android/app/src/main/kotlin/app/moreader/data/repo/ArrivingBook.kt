package app.moreader.data.repo

import app.moreader.data.api.ApiException
import app.moreader.data.download.asApiException
import app.moreader.feature.reader.ArrivingFile
import app.moreader.feature.reader.Span
import app.moreader.marks.mark
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.DelicateCoroutinesApi
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.job
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import okhttp3.Call
import okhttp3.HttpUrl
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.Response
import java.io.File
import java.io.IOException
import java.io.RandomAccessFile
import java.nio.ByteBuffer

/** The server has another file by now, or does not send it in parts: this copy cannot be finished, a whole one can. */
class BookChangedException(
    message: String,
) : IOException(message)

/** What kept an [ArrivingBook] from arriving, for whoever waits for a part of it. */
class NotArrivingException(
    cause: Throwable?,
) : IOException("The rest of the book does not come", cause)

/**
 * A book that is read while it is still on its way (ADR 0035). Over HTTP ranges (`206`) the parts somebody waits for come
 * first; once a page is on screen the rest follows, and when all of it is here [finish] makes it a book of the cache like
 * any other. Until then it is a `.part` file, full of holes, which nothing else takes for a book.
 *
 * All parts are of one file: each answer must have the `ETag` of the first and the size the server listed, or
 * [BookChangedException] ends it. Before the first page a failure ends it too (the screen says that the server is away);
 * after that a part that does not come is asked for again until it does, or the book is closed.
 */
class ArrivingBook(
    /** With the patient timeouts of a transfer. */
    private val client: OkHttpClient,
    private val url: HttpUrl,
    private val part: File,
    override val size: Long,
    parent: CoroutineScope,
    /** Takes the finished file over; returns where it is from then on. */
    private val finish: suspend (part: File, etag: String) -> File,
    private val pausesMs: List<Long> = listOf(1_000, 2_000, 5_000, 10_000),
    private val chunkBytes: Long = CHUNK_BYTES,
    /** Returns when what was written is on the disk, not only on its way to it. */
    private val toDisk: (RandomAccessFile) -> Unit = { it.channel.force(true) },
) : ArrivingFile {
    private val job = SupervisorJob(parent.coroutineContext.job)
    private val scope = CoroutineScope(parent.coroutineContext + job + Dispatchers.IO)
    private val lock = Any()

    /** What is in the file. Guarded by [lock], like [coming]. */
    private val have = Spans()

    /** What is being fetched. */
    private val coming = mutableListOf<Span>()

    /** Changes with everything that arrives or ends: who waits looks again. */
    private val news = MutableStateFlow(0L)
    private val urgent = MutableStateFlow(0)
    private val urgentPlaces = Semaphore(URGENT_AT_ONCE)
    private val moving = Mutex()
    private val pageShown = MutableStateFlow(false)
    private val _waiting = MutableStateFlow(0)
    private val _trouble = MutableStateFlow(false)
    private val _failure = MutableStateFlow<Exception?>(null)

    /** The rest may come, beside or after what is waited for. */
    private val go = MutableStateFlow(false)

    /** Where the part is that was waited for last: what follows it is likely to be read next. */
    @Volatile
    private var near = 0L

    /** All of it is here and where it stays. */
    private val whole = CompletableDeferred<Unit>()

    private var file = part

    @Volatile
    private var etag: String? = null
    private val out: RandomAccessFile

    /** What its file is called until it is whole. */
    val fileName: String get() = part.name

    override val waiting: StateFlow<Int> = _waiting
    override val trouble: StateFlow<Boolean> = _trouble

    /** Why it will never be whole; null while there is hope. An [ApiException] is the server's own no. */
    val failure: StateFlow<Exception?> = _failure

    init {
        part.parentFile?.mkdirs()
        part.delete()
        out = RandomAccessFile(part, "rw")
        try {
            out.setLength(size)
        } catch (e: IOException) {
            out.close()
            part.delete()
            throw e
        }
        scope.launch {
            try {
                bringTheRest()
            } catch (_: NotArrivingException) {
                // [failure] says why, to those who can do something about it.
            }
        }
    }

    override suspend fun <T> withFile(block: suspend (File) -> T): T = moving.withLock { block(file) }

    override fun shown() {
        pageShown.value = true
        go.value = true
    }

    override fun request(spans: List<Span>) {
        val taken =
            synchronized(lock) {
                together(spans.mapNotNull(::inside).flatMap { have.gaps(it, coming) }).also { coming += it }
            }
        for (span in taken) fetch(span, first = true)
    }

    override suspend fun await(span: Span) {
        val wanted = inside(span) ?: return
        if (isHere(wanted)) return
        near = wanted.from
        _waiting.update { it + 1 }
        try {
            while (true) {
                val seen = news.value
                if (isHere(wanted)) return
                _failure.value?.let { throw NotArrivingException(it) }
                if (!job.isActive) throw NotArrivingException(null)
                request(listOf(wanted))
                news.first { it != seen }
            }
        } finally {
            _waiting.update { it - 1 }
        }
    }

    override suspend fun awaitAll() {
        go.value = true
        _waiting.update { it + 1 }
        try {
            whole.await()
        } finally {
            _waiting.update { it - 1 }
        }
    }

    /** The book was left. What is not whole by now is thrown away. */
    fun close() {
        job.cancel()
        whole.completeExceptionally(NotArrivingException(null))
        news.update { it + 1 }
        // After the last write, and not in the middle of a move.
        CoroutineScope(Dispatchers.IO + NonCancellable).launch {
            job.join()
            moving.withLock {
                closeQuietly()
                part.delete()
            }
        }
    }

    // ---- what is here and what is not ----

    private fun inside(span: Span) = Span(maxOf(0, span.from), minOf(size, span.until)).takeIf { it.length > 0 }

    private fun isHere(span: Span) = synchronized(lock) { have.covers(span) }

    /** Small gaps between two parts are fetched along: another request costs more. */
    private fun together(spans: List<Span>): List<Span> {
        val merged = mutableListOf<Span>()
        for (span in spans.sortedBy { it.from }) {
            val last = merged.lastOrNull()
            if (last != null && span.from - last.until <= WORTH_A_REQUEST) {
                merged[merged.lastIndex] = Span(last.from, maxOf(last.until, span.until))
            } else {
                merged += span
            }
        }
        return merged
    }

    // ---- fetching ----

    private suspend fun bringTheRest() {
        withTimeoutOrNull(REST_ANYWAY_MS) { go.first { it } }
        coroutineScope {
            repeat(REST_AT_ONCE) {
                launch {
                    while (true) {
                        urgent.first { it == 0 }
                        val next =
                            synchronized(lock) {
                                val gaps = have.gaps(Span(0, size), coming)
                                (gaps.firstOrNull { it.until > near } ?: gaps.firstOrNull())
                                    ?.let { Span(it.from, minOf(it.until, it.from + chunkBytes)) }
                                    ?.also { coming += it }
                            } ?: break
                        fetch(next, first = false).join()
                    }
                }
            }
        }
        await(Span(0, size))
        val tag = etag.orEmpty()
        // The file had its full length from the first moment: after a phone that went dead nobody could tell zeros from a book.
        // Before anything calls it one, its bytes are on the disk.
        try {
            toDisk(out)
        } catch (e: IOException) {
            return end(NotStoredException(e))
        }
        withContext(NonCancellable) {
            moving.withLock {
                closeQuietly()
                try {
                    file = finish(part, tag)
                    whole.complete(Unit)
                    mark { "book.whole bytes=$size" }
                } catch (e: IOException) {
                    end(e)
                }
            }
        }
    }

    /** [span] is in [coming] already: chosen and taken in one step, so that nobody else fetches it too. */
    @OptIn(DelicateCoroutinesApi::class, ExperimentalCoroutinesApi::class)
    private fun fetch(
        span: Span,
        first: Boolean,
    ): Job {
        if (first) urgent.update { it + 1 }
        // Whatever happens to it, the end of it is heard of.
        return scope.launch(start = CoroutineStart.ATOMIC) {
            try {
                if (first) urgentPlaces.withPermit { bring(span) } else bring(span)
            } finally {
                synchronized(lock) { coming -= span }
                if (first) urgent.update { it - 1 }
                news.update { it + 1 }
            }
        }
    }

    /** Fetches [span], going on after a cut where it stopped. */
    private suspend fun bring(span: Span) {
        var tries = 0
        while (true) {
            currentCoroutineContext().ensureActive()
            if (_failure.value != null) return
            val rest = synchronized(lock) { have.gaps(span, emptyList()).firstOrNull() } ?: return
            try {
                transfer(rest)
                tries = 0
                continue
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                currentCoroutineContext().ensureActive()
                // Another request brought it meanwhile (small gaps are fetched along): what came of this one does not matter
                // any more, and all of the book may be here and moved already.
                if (isHere(rest)) continue
                if (!passes(e)) return end(e)
            }
            _trouble.value = true
            delay(pausesMs[minOf(tries++, pausesMs.lastIndex)])
        }
    }

    /** Whether to ask again after [why]: the network and the server come back, once a page is on screen it is waited for. */
    private fun passes(why: Exception): Boolean =
        when (why) {
            is BookChangedException, is NotStoredException -> false

            is IOException -> pageShown.value

            is ApiException -> pageShown.value && (why.status >= 500 || why.status == 429 || why.status == 408)

            else -> false // nothing that asking again would mend
        }

    private fun end(why: Exception) {
        _failure.compareAndSet(null, why)
        whole.completeExceptionally(NotArrivingException(why))
        news.update { it + 1 }
    }

    /** The file system would not take the bytes: asking the server again does not help. */
    private class NotStoredException(
        cause: IOException,
    ) : IOException("The book cannot be stored", cause)

    private suspend fun transfer(span: Span) {
        val request =
            Request
                .Builder()
                .url(url)
                .header("Accept", "*/*")
                // The bytes as they are: a range of a compressed answer would be of no use.
                .header("Accept-Encoding", "identity")
                .header("Range", "bytes=${span.from}-${span.until - 1}")
                .build()
        answer(client.newCall(request)) { response ->
            if (response.code != 206) {
                // The server's error, or the whole file: a server (or a box in between) that knows no ranges. A range that
                // does not fit (416): the file is shorter by now.
                if (response.isSuccessful || response.code == 416) throw BookChangedException("no part, but HTTP ${response.code}")
                throw response.asApiException()
            }
            check(response, span)
            var at = span.from
            response.body.byteStream().use { input ->
                val buffer = ByteArray(64 * 1024)
                while (at < span.until) {
                    currentCoroutineContext().ensureActive()
                    val n = input.read(buffer, 0, minOf(buffer.size.toLong(), span.until - at).toInt())
                    if (n < 0) throw IOException("The answer stopped early")
                    write(buffer, n, at)
                    synchronized(lock) { have.add(Span(at, at + n)) }
                    at += n
                    _trouble.value = false
                    news.update { it + 1 }
                }
            }
        }
    }

    private fun check(
        response: Response,
        span: Span,
    ) {
        val range = RANGE.matchEntire(response.header("Content-Range").orEmpty())?.groupValues
        val (from, total) = (range?.get(1)?.toLongOrNull() to range?.get(2)?.toLongOrNull())
        if (from != span.from || total != size) throw BookChangedException("another part or another size than asked for")
        // A weak one says that two files are as good as the same, not that their bytes are.
        val tag = response.header("ETag")?.takeUnless { it.startsWith("W/") } ?: throw BookChangedException("no ETag")
        val known = synchronized(lock) { etag ?: tag.also { etag = it } }
        if (tag != known) throw BookChangedException("the file has changed")
    }

    private fun write(
        buffer: ByteArray,
        length: Int,
        at: Long,
    ) {
        try {
            val bytes = ByteBuffer.wrap(buffer, 0, length)
            var to = at
            while (bytes.hasRemaining()) to += out.channel.write(bytes, to)
        } catch (e: IOException) {
            throw NotStoredException(e)
        }
    }

    /** Runs [call] and [block] on its answer; cancelling the coroutine ends a read that is stuck on the network. */
    private suspend fun answer(
        call: Call,
        block: suspend (Response) -> Unit,
    ) = coroutineScope {
        val watcher =
            launch(Dispatchers.Unconfined, start = CoroutineStart.UNDISPATCHED) {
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

    private fun closeQuietly() {
        try {
            out.close()
        } catch (_: IOException) {
            // The file is judged by its size and what arrived, not by this.
        }
    }

    private companion object {
        val RANGE = Regex("bytes (\\d+)-\\d+/(\\d+)")

        /** Enough for the images of a chapter, few enough that the chapter itself is not one of many. */
        const val URGENT_AT_ONCE = 6

        /** Two, so that the line is not empty between one part and the next. */
        const val REST_AT_ONCE = 2
        const val CHUNK_BYTES = 2L * 1024 * 1024

        const val WORTH_A_REQUEST = 32L * 1024
        const val REST_ANYWAY_MS = 10_000L
    }
}

/** Parts of a file, joined where they touch. Not thread-safe. */
internal class Spans {
    private val parts = mutableListOf<Span>()

    fun add(span: Span) {
        if (span.length <= 0) return
        val touching = parts.filter { it.from <= span.until && it.until >= span.from }
        parts -= touching.toSet()
        val joined = Span(
            minOf(span.from, touching.minOfOrNull { it.from } ?: span.from),
            maxOf(
                span.until,
                touching.maxOfOrNull { it.until } ?: 0,
            ),
        )
        parts.add(parts.indexOfFirst { it.from > joined.from }.takeIf { it >= 0 } ?: parts.size, joined)
    }

    fun covers(span: Span): Boolean = span.length <= 0 || parts.any { it.from <= span.from && it.until >= span.until }

    /** What of [span] is neither here nor in [besides]. */
    fun gaps(
        span: Span,
        besides: List<Span>,
    ): List<Span> {
        val gaps = mutableListOf<Span>()
        var at = span.from
        for (taken in (parts + besides).sortedBy { it.from }) {
            if (taken.until <= at) continue
            if (taken.from >= span.until) break
            if (taken.from > at) gaps += Span(at, taken.from)
            at = taken.until
        }
        if (at < span.until) gaps += Span(at, span.until)
        return gaps
    }
}
