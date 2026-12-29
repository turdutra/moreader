package app.moreader.support

import mockwebserver3.MockResponse
import mockwebserver3.RecordedRequest
import mockwebserver3.SocketEffect
import okio.Buffer
import java.util.concurrent.ConcurrentLinkedQueue
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicLong

/** A file of the server that can be asked for in parts, as `GET /api/v1/files/{id}/content` can. */
class Ranges(
    fake: FakeServer,
    val path: String,
    @Volatile var bytes: ByteArray,
) {
    @Volatile
    var etag: String? = "\"${bytes.size}-1\""

    /** False: a server that sends the whole file whatever it is asked. */
    @Volatile
    var known = true

    /** The `Range` of each request. */
    val asked = CopyOnWriteArrayList<String>()

    /** Bytes sent in parts. */
    val sent = AtomicLong()

    /** Given instead, one each, before the file. */
    val answers = ConcurrentLinkedQueue<MockResponse>()

    @Volatile
    var before: () -> Unit = {}
    private val cuts = AtomicInteger()
    private var cutAt = 0

    /** The next answers that are longer than [bytes] are cut there. */
    fun cutAfter(
        bytes: Int,
        times: Int,
    ) {
        cutAt = bytes
        cuts.set(times)
    }

    fun answer(request: RecordedRequest): MockResponse {
        val range = request.headers["Range"]
        asked += range.orEmpty()
        before()
        answers.poll()?.let { return it }
        val file = bytes
        val builder = MockResponse.Builder()
        etag?.let { builder.addHeader("ETag", it) }
        if (range == null || !known) return builder.body(Buffer().write(file)).build()
        val (from, last) = Regex("bytes=(\\d+)-(\\d+)").matchEntire(range)!!.destructured
        val until = minOf(file.size, last.toInt() + 1)
        val part = file.copyOfRange(from.toInt(), until)
        builder.code(206).addHeader("Content-Range", "bytes $from-${until - 1}/${file.size}")
        if (part.size > cutAt && cuts.getAndUpdate { if (it > 0) it - 1 else 0 } > 0) {
            // Promised whole, and the line breaks on the way.
            return builder
                .body(Buffer().write(part, 0, cutAt))
                .setHeader("Content-Length", part.size)
                .onResponseEnd(SocketEffect.CloseSocket())
                .build()
        }
        sent.addAndGet(part.size.toLong())
        return builder.body(Buffer().write(part)).build()
    }

    init {
        fake.on("GET", path, ::answer)
    }
}
