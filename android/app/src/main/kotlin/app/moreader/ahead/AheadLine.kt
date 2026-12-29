package app.moreader.ahead

import app.moreader.marks.marked
import okhttp3.Call
import okhttp3.EventListener
import okhttp3.Interceptor
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.Response
import okhttp3.ResponseBody
import okhttp3.ResponseBody.Companion.asResponseBody
import okio.Buffer
import okio.ForwardingSource
import okio.buffer
import java.io.IOException
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicLong

/**
 * How pages that are made ready come here (ADR 0035): over the app's [client], at most [requests] of them and [bytes] bytes in
 * one start of the app. An answer that is larger than what is left is not read. [stop] ends what is on its way at once: Coil
 * would read an answer to its end although nobody waits for it any more, and the tapped book would share the line with it.
 */
class AheadLine(
    client: OkHttpClient,
    requests: Int = MOST_REQUESTS,
    bytes: Long = MOST_BYTES,
) : Call.Factory {
    /** Enough for this start of the app. */
    class SpentException : IOException("enough was fetched ahead")

    private val left = AtomicInteger(requests)
    private val room = AtomicLong(bytes)

    @Volatile
    private var call: Call? = null

    private val client =
        client
            .newBuilder()
            // It waits for a free line, and must not find itself on it.
            .eventListenerFactory { EventListener.NONE }
            .marked()
            // Before those that take a failure for a sign that the server is away.
            .apply { interceptors().add(0, Interceptor(::limited)) }
            .build()

    val spent: Boolean get() = left.get() <= 0 || room.get() <= 0

    override fun newCall(request: Request): Call = client.newCall(request).also { call = it }

    fun stop() {
        call?.cancel()
    }

    private fun limited(chain: Interceptor.Chain): Response {
        if (left.getAndUpdate { maxOf(0, it - 1) } <= 0) throw SpentException()
        val response = chain.proceed(chain.request())
        if (response.body.contentLength() > room.get()) {
            // Enough: not on with smaller ones until nothing is left either.
            room.set(0)
            response.close()
            throw SpentException()
        }
        return response.newBuilder().body(counted(response.body)).build()
    }

    private fun counted(body: ResponseBody): ResponseBody =
        object : ForwardingSource(body.source()) {
            override fun read(
                sink: Buffer,
                byteCount: Long,
            ): Long {
                val n = super.read(sink, byteCount)
                if (n > 0 && room.addAndGet(-n) < 0) throw SpentException()
                return n
            }
        }.buffer().asResponseBody(body.contentType(), body.contentLength())

    companion object {
        const val MOST_REQUESTS = 9

        /** A page is 175 to 700 KB, some are 1.6 MB. */
        const val MOST_BYTES = 8L * 1024 * 1024
    }
}
