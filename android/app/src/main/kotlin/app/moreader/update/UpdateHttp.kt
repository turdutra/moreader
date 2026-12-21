package app.moreader.update

import app.moreader.data.net.forStreaming
import kotlinx.coroutines.CoroutineDispatcher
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
import java.io.IOException
import java.util.concurrent.atomic.AtomicReference

private const val MAX_REDIRECTS = 5
private val REDIRECTS = setOf(301, 302, 303, 307, 308)

/**
 * The updater's requests to GitHub, over the app's one client (User-Agent `moreader-android/<version>`; the bearer
 * token goes only to the user's own server). That client follows no redirects and GitHub's downloads are one, so they
 * are followed here, each hop through the client's guards, and never from https down to http. No call timeout: an APK
 * takes as long as the network needs.
 */
class UpdateHttp(
    client: OkHttpClient,
    private val io: CoroutineDispatcher = Dispatchers.IO,
) {
    private val client = client.forStreaming()

    /** Runs [read] on the final answer of [request], on an IO thread; cancelling the coroutine aborts the transfer. */
    suspend fun <T> get(
        request: Request,
        read: (Response, ensureActive: () -> Unit) -> T,
    ): T =
        coroutineScope {
            val call = AtomicReference<Call?>()
            val watcher =
                launch(Dispatchers.Unconfined, start = CoroutineStart.UNDISPATCHED) {
                    try {
                        awaitCancellation()
                    } finally {
                        call.get()?.cancel()
                    }
                }
            try {
                withContext(io) {
                    try {
                        follow(request, call).use { response -> read(response) { ensureActive() } }
                    } catch (e: IOException) {
                        // A cancelled call fails with an IOException: that is the cancellation, not an error.
                        ensureActive()
                        throw e
                    }
                }
            } finally {
                // Harmless when the request is over: cancelling a finished call does nothing.
                watcher.cancel()
            }
        }

    private fun follow(
        first: Request,
        current: AtomicReference<Call?>,
    ): Response {
        var request = first
        repeat(MAX_REDIRECTS + 1) {
            val call = client.newCall(request)
            current.set(call)
            val response = call.execute()
            if (response.code !in REDIRECTS) return response
            val next = response.header("Location")?.let { request.url.resolve(it) }
            response.close()
            if (next == null || downgrades(first.url, next)) throw IOException("refused redirect")
            request = request.newBuilder().url(next).build()
        }
        throw IOException("too many redirects")
    }

    private fun downgrades(
        from: HttpUrl,
        to: HttpUrl,
    ) = from.isHttps && !to.isHttps
}
