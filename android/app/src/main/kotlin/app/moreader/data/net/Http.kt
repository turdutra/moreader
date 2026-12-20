package app.moreader.data.net

import okhttp3.HttpUrl
import okhttp3.Interceptor
import okhttp3.OkHttpClient
import okhttp3.Response
import java.io.IOException
import java.util.concurrent.TimeUnit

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
    ): OkHttpClient =
        OkHttpClient
            .Builder()
            .followRedirects(false)
            .followSslRedirects(false)
            .connectTimeout(15, TimeUnit.SECONDS)
            .readTimeout(30, TimeUnit.SECONDS)
            .callTimeout(90, TimeUnit.SECONDS)
            .addInterceptor(CleartextGuardInterceptor(policy))
            .addInterceptor(AuthInterceptor(auth, userAgent))
            .build()
}

/**
 * The same client (guard, bearer token, connection pool) without the call timeout, for streams that
 * stay open for a long time: Media3 reads audio through this. [OkHttpClient.newBuilder] shares
 * everything but what is changed here, so the cleartext rule still applies to every request.
 */
fun OkHttpClient.forStreaming(): OkHttpClient =
    newBuilder()
        .callTimeout(0, TimeUnit.SECONDS)
        .readTimeout(60, TimeUnit.SECONDS)
        .build()
