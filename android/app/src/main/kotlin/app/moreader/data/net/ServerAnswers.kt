package app.moreader.data.net

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import okhttp3.Interceptor
import okhttp3.Response
import java.io.IOException
import java.net.InetAddress
import java.net.UnknownHostException
import java.util.concurrent.ExecutionException
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import java.util.concurrent.TimeoutException

/**
 * The server could not be reached properly. Together with every other [IOException] of a request (no route, DNS,
 * timeouts, TLS) this is the one meaning of "offline": cached data and a small line, never an error and never a
 * reason to sign out or to delete anything.
 */
class ServerUnreachableException(
    message: String,
    cause: Throwable? = null,
) : IOException(message, cause)

/**
 * The one place that decides whether an answer is the server's (ADR 0015). Not ours, and so "unreachable": a redirect
 * (our server never sends one; a captive portal does), a web page, a gateway error of a proxy or of Cloudflare, and a
 * 401, 403 or 404 without our JSON error (those end sessions and delete downloads, so only our server may say them).
 */
object ServerAnswers {
    private val GATEWAY = setOf(502, 503, 504, 511, 407) + (520..530)
    private val DECIDING = setOf(401, 403, 404)
    private const val PEEK_BYTES = 64L * 1024

    fun isOurs(response: Response): Boolean {
        val code = response.code
        if (code == 304) return true
        if (code in 300..399) return false
        val html = response.header("Content-Type").orEmpty().startsWith("text/html", ignoreCase = true)
        if (code < 300) return !html
        if (hasOurError(response)) return true
        return code !in GATEWAY && code !in DECIDING && !html
    }

    /** `{"error": "...", "message": "..."}`: the server's `ErrorBody`. */
    private fun hasOurError(response: Response): Boolean =
        runCatching {
            val body = Json.parseToJsonElement(response.peekBody(PEEK_BYTES).string()) as JsonObject
            (body["error"] as JsonPrimitive).isString && (body["message"] as JsonPrimitive).isString
        }.getOrDefault(false)
}

/** Judges every answer of the signed-in server and tells [Reachability]; other hosts pass untouched. */
class ServerAnswersInterceptor(
    private val auth: AuthState,
    private val reachability: () -> Reachability?,
) : Interceptor {
    override fun intercept(chain: Interceptor.Chain): Response {
        val request = chain.request()
        val base = auth.credentials?.baseUrl
        val url = request.url
        if (base == null || url.scheme != base.scheme || url.host != base.host || url.port != base.port) {
            return chain.proceed(request)
        }
        val started = System.nanoTime()
        val response =
            try {
                chain.proceed(request)
            } catch (e: IOException) {
                // A cancelled call says nothing, unless it had hung long enough to be a timeout.
                val limit = minOf(HUNG_MS, chain.readTimeoutMillis() * 9L / 10)
                val hung = System.nanoTime() - started >= TimeUnit.MILLISECONDS.toNanos(limit)
                if (!chain.call().isCanceled() || hung) reachability()?.suspect(e)
                throw e
            }
        if (!ServerAnswers.isOurs(response)) {
            response.close()
            val error =
                ServerUnreachableException("The server cannot be reached (an answer that is not its own, HTTP ${response.code})")
            reachability()?.suspect(error)
            throw error
        }
        reachability()?.reached()
        return response
    }

    private companion object {
        const val HUNG_MS = 2_500L
    }
}

/**
 * [delegate] with a time limit: a resolver that never answers (a dead DNS server, a half-up VPN) must not hold a
 * request far beyond its connect timeout, which does not cover the lookup.
 */
class BoundedDns(
    private val delegate: okhttp3.Dns = okhttp3.Dns.SYSTEM,
    private val timeoutMs: Long = 3_000,
) : okhttp3.Dns {
    private val threads =
        Executors.newCachedThreadPool { r -> Thread(r, "moreader-dns").apply { isDaemon = true } }

    override fun lookup(hostname: String): List<InetAddress> {
        val lookup = threads.submit<List<InetAddress>> { delegate.lookup(hostname) }
        return try {
            lookup.get(timeoutMs, TimeUnit.MILLISECONDS)
        } catch (e: TimeoutException) {
            lookup.cancel(true)
            throw UnknownHostException("DNS did not answer for $hostname").apply { initCause(e) }
        } catch (e: ExecutionException) {
            throw e.cause as? UnknownHostException ?: UnknownHostException(hostname).apply { initCause(e) }
        } catch (e: InterruptedException) {
            Thread.currentThread().interrupt()
            throw UnknownHostException(hostname).apply { initCause(e) }
        }
    }
}
