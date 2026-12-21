package app.moreader.support

import app.moreader.data.api.MoreaderApi
import app.moreader.data.net.AuthState
import app.moreader.data.net.CleartextPolicy
import app.moreader.data.net.HttpClientFactory
import app.moreader.data.net.ServerUrl
import mockwebserver3.Dispatcher
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import mockwebserver3.RecordedRequest
import okhttp3.HttpUrl
import okhttp3.OkHttpClient
import java.util.concurrent.CopyOnWriteArrayList

/** A scripted moreader server: answers by method and path, and records what it was asked. */
class FakeServer {
    val server = MockWebServer()
    val requests = CopyOnWriteArrayList<RecordedRequest>()
    private val routes = mutableMapOf<String, (RecordedRequest) -> MockResponse>()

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
        server.start()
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

/** The app's real HTTP stack (guard + auth) pointed at a local server over plain http, confirmed. */
class TestHttp(
    confirmedHosts: Collection<HttpUrl> = emptyList(),
) {
    val policy = CleartextPolicy().apply { replaceAll(confirmedHosts.map(ServerUrl::hostKey)) }
    val auth = AuthState()
    val client: OkHttpClient = HttpClientFactory.create(policy, auth, "moreader-test")

    fun api(base: HttpUrl) = MoreaderApi(base, client)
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

    override suspend fun save(
        serverId: Long,
        token: String,
    ) {
        if (failOnSave) throw java.security.GeneralSecurityException("keystore unavailable")
        tokens[serverId] = token
    }

    override suspend fun load(serverId: Long) = tokens[serverId]

    override suspend fun clear(serverId: Long) {
        tokens.remove(serverId)
    }

    override suspend fun clearAll() = tokens.clear()
}
