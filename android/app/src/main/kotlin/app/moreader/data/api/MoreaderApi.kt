package app.moreader.data.api

import app.moreader.data.model.ItemKind
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.serialization.SerializationException
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.Json
import okhttp3.Call
import okhttp3.Callback
import okhttp3.HttpUrl
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.Response
import java.io.IOException
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException

/** The server answered with an error status. */
class ApiException(
    val status: Int,
    val code: String?,
    message: String,
    val retryAfterSeconds: Long? = null,
) : Exception(message) {
    val isUnauthorized get() = status == 401
}

/** The server answered 2xx with a body this app cannot read (version mismatch, or not moreader). */
class BadResponseException(
    message: String,
    cause: Throwable? = null,
) : Exception(message, cause)

val ApiJson =
    Json {
        ignoreUnknownKeys = true
        explicitNulls = false
        encodeDefaults = false
    }

/**
 * Thin client over openapi.json for one server. Network failures surface as [IOException],
 * error statuses as [ApiException]. Each call names its [Endpoint] so the contract test sees it.
 */
class MoreaderApi(
    val baseUrl: HttpUrl,
    private val client: OkHttpClient,
    private val json: Json = ApiJson,
) {
    suspend fun info(): ServerInfoDto = get(Endpoints.info, ServerInfoDto.serializer())

    suspend fun login(
        username: String,
        password: String,
        deviceName: String?,
    ): LoginResponseDto =
        send(
            Endpoints.login,
            LoginResponseDto.serializer(),
            body = json.encodeToString(LoginRequestDto.serializer(), LoginRequestDto(username, password, deviceName)),
        )

    suspend fun logout() {
        execute(request(Endpoints.logout, body = "")).use { }
    }

    suspend fun me(): UserInfoDto = get(Endpoints.me, UserInfoDto.serializer())

    suspend fun listWorks(
        limit: Int,
        offset: Int,
        query: String?,
        kind: ItemKind?,
    ): WorkPageDto =
        get(
            Endpoints.listWorks,
            WorkPageDto.serializer(),
            query =
                buildMap {
                    put("limit", limit.toString())
                    put("offset", offset.toString())
                    if (!query.isNullOrBlank()) put("q", query.trim())
                    if (kind != null && kind != ItemKind.Unknown) put("kind", kind.wire)
                },
        )

    suspend fun work(id: Long): WorkDetailDto = get(Endpoints.getWork, WorkDetailDto.serializer(), pathArgs = mapOf("id" to id.toString()))

    suspend fun continueReading(limit: Int): List<ContinueEntryDto> =
        get(
            Endpoints.listContinue,
            ListSerializer(ContinueEntryDto.serializer()),
            query = mapOf("limit" to limit.toString()),
        )

    /** Where a server-relative path such as a work's `cover_url` lives for this server. */
    fun resolve(
        path: String,
        query: Map<String, String> = emptyMap(),
    ): HttpUrl = resolveOnBase(baseUrl, path, query)

    private suspend fun <T> get(
        endpoint: Endpoint,
        serializer: kotlinx.serialization.KSerializer<T>,
        pathArgs: Map<String, String> = emptyMap(),
        query: Map<String, String> = emptyMap(),
    ): T = decode(execute(request(endpoint, pathArgs, query)), serializer)

    private suspend fun <T> send(
        endpoint: Endpoint,
        serializer: kotlinx.serialization.KSerializer<T>,
        body: String,
    ): T = decode(execute(request(endpoint, body = body)), serializer)

    private fun request(
        endpoint: Endpoint,
        pathArgs: Map<String, String> = emptyMap(),
        query: Map<String, String> = emptyMap(),
        body: String? = null,
    ): Request {
        require(query.keys.all { it in endpoint.query }) { "undeclared query parameter for ${endpoint.operationId}" }
        var path = endpoint.path
        for ((name, value) in pathArgs) path = path.replace("{$name}", value)
        val builder = Request.Builder().url(resolveOnBase(baseUrl, path, query)).header("Accept", "application/json")
        return if (body == null) {
            check(endpoint.method == "GET") { "body missing for ${endpoint.method}" }
            builder.get().build()
        } else {
            builder.method(endpoint.method, body.toRequestBody(JSON_MEDIA)).build()
        }
    }

    private fun <T> decode(
        response: Response,
        serializer: kotlinx.serialization.KSerializer<T>,
    ): T =
        response.use {
            val text = it.body.string()
            try {
                json.decodeFromString(serializer, text)
            } catch (e: SerializationException) {
                throw BadResponseException("Unexpected answer from the server", e)
            } catch (e: IllegalArgumentException) {
                throw BadResponseException("Unexpected answer from the server", e)
            }
        }

    /** Runs the call without blocking a thread, cancelling it with the coroutine. */
    private suspend fun execute(request: Request): Response {
        val response =
            suspendCancellableCoroutine { cont ->
                val call = client.newCall(request)
                cont.invokeOnCancellation { call.cancel() }
                call.enqueue(
                    object : Callback {
                        override fun onFailure(
                            call: Call,
                            e: IOException,
                        ) {
                            if (cont.isActive) cont.resumeWithException(e)
                        }

                        override fun onResponse(
                            call: Call,
                            response: Response,
                        ) {
                            if (cont.isActive) cont.resume(response) else response.close()
                        }
                    },
                )
            }
        if (response.isSuccessful) return response
        response.use { throw errorOf(it) }
    }

    private fun errorOf(response: Response): ApiException {
        val body = runCatching { response.body.string() }.getOrDefault("")
        val parsed = runCatching { json.decodeFromString(ErrorBodyDto.serializer(), body) }.getOrNull()
        return ApiException(
            status = response.code,
            code = parsed?.error,
            message = parsed?.message ?: "HTTP ${response.code}",
            retryAfterSeconds = response.header("Retry-After")?.toLongOrNull(),
        )
    }

    private companion object {
        val JSON_MEDIA = "application/json".toMediaType()
    }
}

/** Appends a server path (`/api/v1/...`) to the server's base URL, keeping a path prefix. */
fun resolveOnBase(
    base: HttpUrl,
    path: String,
    query: Map<String, String> = emptyMap(),
): HttpUrl {
    val builder = base.newBuilder().addEncodedPathSegments(path.trimStart('/'))
    for ((name, value) in query) builder.addQueryParameter(name, value)
    return builder.build()
}
