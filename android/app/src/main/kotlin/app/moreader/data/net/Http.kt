package app.moreader.data.net

import app.moreader.marks.marked
import okhttp3.Dispatcher
import okhttp3.HttpUrl
import okhttp3.Interceptor
import okhttp3.OkHttpClient
import okhttp3.Response
import java.io.IOException
import java.net.InetAddress
import java.net.Socket
import java.util.concurrent.TimeUnit
import javax.net.SocketFactory

/**
 * The hosts the user confirmed for plain `http://`. See docs in android/README.md ("Cleartext and
 * Tailscale"): Android's networkSecurityConfig cannot be changed at runtime, so the platform
 * allows cleartext and this policy is the real gate, enforced for every request by
 * [CleartextGuardInterceptor] on the app's one OkHttpClient.
 *
 * Fail closed: until the confirmed hosts are loaded, only HTTPS passes.
 */
class CleartextPolicy {
    @Volatile
    private var allowed: Set<String> = emptySet()

    fun isAllowed(url: HttpUrl): Boolean = url.isHttps || ServerUrl.hostKey(url) in allowed

    fun isHostKeyAllowed(key: String): Boolean = key in allowed

    fun replaceAll(hostKeys: Collection<String>) {
        allowed = hostKeys.toSet()
    }

    fun allow(hostKey: String) {
        allowed = allowed + hostKey
    }
}

class CleartextNotAllowedException(
    val hostKey: String,
) : IOException("Plain http:// to $hostKey is not allowed: confirm the server in the app, or use https")

class CleartextGuardInterceptor(
    private val policy: CleartextPolicy,
) : Interceptor {
    override fun intercept(chain: Interceptor.Chain): Response {
        val url = chain.request().url
        if (!policy.isAllowed(url)) throw CleartextNotAllowedException(ServerUrl.hostKey(url))
        return chain.proceed(chain.request())
    }
}

/** The signed-in server and its token; the interceptor sends it to that server only. */
class AuthState {
    data class Credentials(
        val baseUrl: HttpUrl,
        val token: String,
    )

    @Volatile
    var credentials: Credentials? = null
}

class AuthInterceptor(
    private val auth: AuthState,
    private val userAgent: String,
) : Interceptor {
    override fun intercept(chain: Interceptor.Chain): Response {
        val request = chain.request()
        val builder = request.newBuilder().header("User-Agent", userAgent)
        val creds = auth.credentials
        if (creds != null && sameOrigin(request.url, creds.baseUrl)) {
            builder.header("Authorization", "Bearer ${creds.token}")
        }
        return chain.proceed(builder.build())
    }

    private fun sameOrigin(
        a: HttpUrl,
        b: HttpUrl,
    ) = a.scheme == b.scheme && a.host == b.host && a.port == b.port
}

/** How long an interactive request may take. Downloads and uploads use [forTransfers]. */
data class HttpTimeouts(
    val connectMs: Long = 3_000,
    val readMs: Long = 8_000,
    val callMs: Long = 8_000,
)

private const val REQUESTS_AT_ONCE = 12

/** Few enough that a page of covers does not take the whole line from what was tapped. */
private const val IMAGES_AT_ONCE = 6

/**
 * Sockets that send at once what they are given (`TCP_NODELAY`; OkHttp leaves the system's default). Otherwise a small
 * request waits until the server has acknowledged the one before it: a whole round trip, 185 ms on the way to a server at
 * home, for every request that goes out right behind another one and for the first one on each new connection.
 */
internal object PromptSockets : SocketFactory() {
    private val system: SocketFactory = getDefault()

    private fun Socket.prompt() = apply { tcpNoDelay = true }

    override fun createSocket(): Socket = system.createSocket().prompt()

    override fun createSocket(
        host: String,
        port: Int,
    ): Socket = system.createSocket(host, port).prompt()

    override fun createSocket(
        host: String,
        port: Int,
        localHost: InetAddress,
        localPort: Int,
    ): Socket = system.createSocket(host, port, localHost, localPort).prompt()

    override fun createSocket(
        host: InetAddress,
        port: Int,
    ): Socket = system.createSocket(host, port).prompt()

    override fun createSocket(
        address: InetAddress,
        port: Int,
        localAddress: InetAddress,
        localPort: Int,
    ): Socket = system.createSocket(address, port, localAddress, localPort).prompt()
}

object HttpClientFactory {
    /**
     * The one client for all network traffic (API, covers, later downloads and streaming).
     * No redirects: the server never redirects, and a redirect must not move a request to another
     * scheme or host behind the guard's back.
     */
    fun create(
        policy: CleartextPolicy,
        auth: AuthState,
        userAgent: String,
        timeouts: HttpTimeouts = HttpTimeouts(),
        dns: okhttp3.Dns = BoundedDns(),
        line: LineUse? = null,
        reachability: () -> Reachability? = { null },
    ): OkHttpClient =
        OkHttpClient
            .Builder()
            .followRedirects(false)
            .followSslRedirects(false)
            .connectTimeout(timeouts.connectMs, TimeUnit.MILLISECONDS)
            .readTimeout(timeouts.readMs, TimeUnit.MILLISECONDS)
            .writeTimeout(timeouts.readMs, TimeUnit.MILLISECONDS)
            .callTimeout(timeouts.callMs, TimeUnit.MILLISECONDS)
            .dns(dns)
            .socketFactory(PromptSockets)
            // The few API calls never wait for each other; images have places of their own ([forImages]).
            .dispatcher(Dispatcher().apply { maxRequestsPerHost = REQUESTS_AT_ONCE })
            .addInterceptor(CleartextGuardInterceptor(policy))
            .addInterceptor(AuthInterceptor(auth, userAgent))
            .addInterceptor(ServerAnswersInterceptor(auth, reachability))
            .marked(line)
            .build()
}

/**
 * The same client for the pictures of one kind (covers, comic pages): they queue among themselves and never hold back a
 * request a screen waits for.
 */
fun OkHttpClient.forImages(): OkHttpClient =
    newBuilder().dispatcher(Dispatcher().apply { maxRequestsPerHost = IMAGES_AT_ONCE }).build()

/**
 * The same client (guard, bearer token, connection pool) with patient timeouts, for downloads, streams and other
 * transfers that take long on a slow link: no limit on the whole call. [OkHttpClient.newBuilder] shares everything
 * but what is changed here, so the cleartext rule still applies to every request.
 */
fun OkHttpClient.forTransfers(): OkHttpClient =
    newBuilder()
        .callTimeout(0, TimeUnit.SECONDS)
        .connectTimeout(15, TimeUnit.SECONDS)
        .readTimeout(60, TimeUnit.SECONDS)
        .writeTimeout(60, TimeUnit.SECONDS)
        .build()
