package app.moreader.data.api

import app.moreader.data.model.ItemKind
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import kotlinx.serialization.SerializationException
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.builtins.nullable
import kotlinx.serialization.json.Json
import okhttp3.Call
import okhttp3.Callback
import okhttp3.HttpUrl
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.Response
import java.io.File
import java.io.IOException
import java.util.concurrent.TimeUnit
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException

/** The server answered with an error status. */
class ApiException(
    val status: Int,
    val code: String?,
    message: String,
    val retryAfterSeconds: Long? = null,
    /** The start of the error body as text, for the few errors that carry data (`409 stale_progress`). */
    val body: String? = null,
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

    /** The signed-in user's position in an item, or null if they have not started it. */
    suspend fun progress(itemId: Long): ProgressInfoDto? =
        get(Endpoints.getProgress, ProgressInfoDto.serializer().nullable, pathArgs = mapOf("id" to itemId.toString()))

    /**
     * Saves a position (last write wins by `updated_at`). Returns what the server stored, or the
     * newer position it already had ([ProgressSaveResult.Stale], the `409`).
     */
    suspend fun saveProgress(
        itemId: Long,
        request: PutProgressRequestDto,
    ): ProgressSaveResult {
        val body = json.encodeToString(PutProgressRequestDto.serializer(), request)
        return try {
            ProgressSaveResult.Saved(
                decode(
                    execute(request(Endpoints.putProgress, mapOf("id" to itemId.toString()), body = body)),
                    ProgressInfoDto.serializer(),
                ),
            )
        } catch (e: ApiException) {
            if (e.status != 409 || e.code != "stale_progress") throw e
            val conflict =
                try {
                    json.decodeFromString(ProgressConflictDto.serializer(), e.body.orEmpty())
                } catch (_: SerializationException) {
                    throw BadResponseException("Unexpected answer from the server", e)
                }
            ProgressSaveResult.Stale(conflict.current)
        }
    }

    suspend fun itemFiles(itemId: Long): List<FileInfoDto> =
        get(Endpoints.listItemFiles, ListSerializer(FileInfoDto.serializer()), pathArgs = mapOf("id" to itemId.toString()))

    suspend fun devices(): List<DeviceInfoDto> = get(Endpoints.listDevices, ListSerializer(DeviceInfoDto.serializer()))

    /**
     * Downloads a file into [destination] (written to a sibling `.part` file first, then renamed, so a
     * failed download never leaves a half book). With [ifNoneMatch] the server may answer
     * `304`: [FileDownload.notModified], and [destination] is left alone. Runs on the app's own client
     * (guard, token, user agent), only without the 90 s limit of a whole call, which a large book on
     * a slow link would hit; `newBuilder()` shares the interceptors and the connection pool.
     */
    suspend fun downloadFile(
        fileId: Long,
        destination: File,
        ifNoneMatch: String? = null,
        onProgress: (bytes: Long, total: Long) -> Unit = { _, _ -> },
    ): FileDownload {
        val builder =
            Request
                .Builder()
                .url(resolveOnBase(baseUrl, Endpoints.getFileContent.path.replace("{id}", fileId.toString())))
                .header("Accept", "*/*")
        if (ifNoneMatch != null) builder.header("If-None-Match", ifNoneMatch)
        val longClient = client
            .newBuilder()
            .callTimeout(0, TimeUnit.MILLISECONDS)
            .readTimeout(60, TimeUnit.SECONDS)
            .build()
        val response = execute(builder.get().build(), longClient, accept304 = ifNoneMatch != null)
        return response.use {
            if (it.code == 304) return@use FileDownload(notModified = true, etag = ifNoneMatch)
            val total = it.body.contentLength()
            val part = File(destination.path + ".part")
            withContext(Dispatchers.IO) {
                try {
                    destination.parentFile?.mkdirs()
                    var done = 0L
                    it.body.byteStream().use { input ->
                        part.outputStream().use { output ->
                            val buffer = ByteArray(64 * 1024)
                            while (true) {
                                val n = input.read(buffer)
                                if (n < 0) break
                                output.write(buffer, 0, n)
                                done += n
                                onProgress(done, total)
                            }
                        }
                    }
                    if (total >= 0 && done != total) throw IOException("The download stopped early ($done of $total bytes).")
                    if (!part.renameTo(destination)) {
                        part.copyTo(destination, overwrite = true)
                    }
                } finally {
                    part.delete()
                }
            }
            FileDownload(notModified = false, etag = it.header("ETag"))
        }
    }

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
    private suspend fun execute(
        request: Request,
        callClient: OkHttpClient = client,
        accept304: Boolean = false,
    ): Response {
        val response =
            suspendCancellableCoroutine { cont ->
                val call = callClient.newCall(request)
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
        if (response.isSuccessful || (accept304 && response.code == 304)) return response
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
            body = body.take(MAX_ERROR_BODY),
        )
    }

    private companion object {
        val JSON_MEDIA = "application/json".toMediaType()
        const val MAX_ERROR_BODY = 64 * 1024
    }
}

sealed interface ProgressSaveResult {
    /** The server stored the position and returns the row. */
    data class Saved(
        val info: ProgressInfoDto,
    ) : ProgressSaveResult

    /** `409`: the server's position is newer (another device read on). */
    data class Stale(
        val current: ProgressInfoDto,
    ) : ProgressSaveResult
}

/** [etag] is what to send as `If-None-Match` next time. */
data class FileDownload(
    val notModified: Boolean,
    val etag: String?,
)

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
