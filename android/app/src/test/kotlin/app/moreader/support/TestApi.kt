package app.moreader.support

import app.moreader.data.api.MoreaderApi
import app.moreader.data.net.AuthState
import app.moreader.data.net.CleartextPolicy
import app.moreader.data.net.HttpClientFactory
import app.moreader.data.net.HttpTimeouts
import app.moreader.data.net.Reachability
import app.moreader.data.net.ServerUrl
import mockwebserver3.Dispatcher
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import mockwebserver3.RecordedRequest
import mockwebserver3.SocketEffect
import okhttp3.HttpUrl
import okhttp3.OkHttpClient
import java.io.IOException
import java.util.concurrent.CopyOnWriteArrayList

/** A scripted moreader server: answers by method and path, and records what it was asked. */
class FakeServer {
    val server = MockWebServer()
    val requests = CopyOnWriteArrayList<RecordedRequest>()
    private val routes = mutableMapOf<String, (RecordedRequest) -> MockResponse>()
    private var started = false

    /** While set, the server answers nothing the app can use. */
    @Volatile
    var broken: Broken? = null

    fun on(
        method: String,
        path: String,
        handler: (RecordedRequest) -> MockResponse,
    ) {
        routes["$method $path"] = handler
    }

    fun json(
        method: String,
        path: String,
        body: String,
        code: Int = 200,
    ) = on(method, path) { jsonResponse(body, code) }

    fun start(): FakeServer {
        server.dispatcher =
            object : Dispatcher() {
                override fun dispatch(request: RecordedRequest): MockResponse {
                    requests += request
                    broken?.let { return it.answer() }
                    val path = request.url.encodedPath
                    val handler =
                        routes["${request.method} $path"]
                            ?: return MockResponse
                                .Builder()
                                .code(404)
                                .body("""{"error":"not_found","message":"no route"}""")
                                .build()
                    return handler(request)
                }
            }
        // Asked again by a test that opens a second screen over it.
        if (!started) server.start()
        started = true
        return this
    }

    val baseUrl: HttpUrl get() = server.url("/")

    fun stop() = server.close()

    companion object {
        fun jsonResponse(
            body: String,
            code: Int = 200,
            vararg headers: Pair<String, String>,
        ): MockResponse {
            val builder =
                MockResponse
                    .Builder()
                    .code(code)
                    .addHeader("Content-Type", "application/json")
                    .body(body)
            headers.forEach { (k, v) -> builder.addHeader(k, v) }
            return builder.build()
        }
    }
}

/** The ways a network or a box in between can stand where the server should be. */
enum class Broken {
    Closed,
    NeverAnswers,
    PortalPage,
    PortalRedirect,
    BadGateway,
    CloudflareTimeout,
    HtmlUnauthorized,
    ;

    fun answer(): MockResponse {
        fun html(
            code: Int,
            vararg headers: Pair<String, String>,
        ) = MockResponse
            .Builder()
            .code(code)
            .addHeader("Content-Type", "text/html; charset=utf-8")
            .apply { headers.forEach { (k, v) -> addHeader(k, v) } }
            .body("<html><body>Sign in to the Wi-Fi</body></html>")
            .build()
        return when (this) {
            Closed -> MockResponse.Builder().onResponseStart(SocketEffect.CloseSocket()).build()
            NeverAnswers -> MockResponse.Builder().onResponseStart(SocketEffect.Stall).build()
            PortalPage -> html(200)
            PortalRedirect -> html(302, "Location" to "http://portal.example/login")
            BadGateway -> html(502)
            CloudflareTimeout -> html(522)
            HtmlUnauthorized -> html(401)
        }
    }
}

/** The app's real HTTP stack (guard + auth) pointed at a local server over plain http, confirmed. */
class TestHttp(
    confirmedHosts: Collection<HttpUrl> = emptyList(),
    timeouts: HttpTimeouts = HttpTimeouts(),
    private val reachability: Reachability? = null,
) {
    /** While set, every request fails with it before reaching the server: no route, DNS, TLS. */
    @Volatile
    var down: IOException? = null

    val policy = CleartextPolicy().apply { replaceAll(confirmedHosts.map(ServerUrl::hostKey)) }
    val auth = AuthState()
    val client: OkHttpClient =
        HttpClientFactory
            .create(policy, auth, "moreader-test", timeouts, reachability = { reachability })
            .newBuilder()
            .addNetworkInterceptor { chain -> down?.let { throw it } ?: chain.proceed(chain.request()) }
            .build()

    fun api(
        base: HttpUrl,
        synced: suspend () -> Long = { 0 },
        onRestored: () -> Unit = {},
    ) = MoreaderApi(base, client, reachability = reachability, synced = synced, onRestored = onRestored)
}

object Json {
    fun work(
        id: Long,
        title: String,
        authors: String = "Someone",
        kinds: String = "\"epub\"",
        cover: Boolean = false,
        /** `1,2`: the `library_ids` of the answer. */
        libraries: String = "",
    ) = """{"id":$id,"title":"$title","authors":[{"id":$id,"name":"$authors","role":"author"}],""" +
        """"kinds":[$kinds],"missing":false,"library_ids":[$libraries]""" +
        (if (cover) ""","cover_url":"/api/v1/works/$id/cover" """ else "") + "}"

    fun page(
        total: Int,
        offset: Int,
        vararg works: String,
    ) = """{"total":$total,"limit":50,"offset":$offset,"items":[${works.joinToString(",")}]}"""

    const val SERVER_INFO = """{"name":"Test shelf","version":"0.1.0","setup_required":false}"""
    const val LOGIN = """{"token":"tok-123","user":{"id":7,"username":"arthur","role":"admin"}}"""
}

/** Runs [block] (which may suspend) and returns the exception of type [T] it must throw. */
suspend inline fun <reified T : Throwable> expectThrows(block: suspend () -> Unit): T {
    try {
        block()
    } catch (e: Throwable) {
        if (e is T) return e
        throw e
    }
    throw AssertionError("expected ${T::class.simpleName}, but nothing was thrown")
}

class InMemoryTokenStore : app.moreader.data.auth.TokenStore {
    val tokens = mutableMapOf<Long, String>()
    var failOnSave = false

    /** The Keystore has lost the key, or does not answer now. */
    var unreadable = false
    private val cleared = mutableSetOf<Long>()

    override suspend fun save(
        serverId: Long,
        token: String,
    ) {
        if (failOnSave) throw java.security.GeneralSecurityException("keystore unavailable")
        tokens[serverId] = token
        cleared -= serverId
    }

    override suspend fun load(serverId: Long) = tokens[serverId].takeUnless { unreadable }

    override suspend fun cleared(serverId: Long) = serverId in cleared

    override suspend fun clear(serverId: Long) {
        tokens.remove(serverId)
        cleared += serverId
    }

    override suspend fun clearAll() = tokens.clear()
}
