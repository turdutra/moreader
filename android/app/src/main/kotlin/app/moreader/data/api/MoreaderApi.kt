package app.moreader.data.api

import app.moreader.data.model.ItemKind
import app.moreader.data.net.Reachability
import app.moreader.data.net.ServerUnreachableException
import app.moreader.data.net.forTransfers
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import kotlinx.serialization.SerializationException
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.builtins.nullable
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import okhttp3.Call
import okhttp3.Callback
import okhttp3.HttpUrl
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.MultipartBody
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.asRequestBody
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.Response
import java.io.File
import java.io.IOException
import java.util.concurrent.TimeUnit
import kotlin.coroutines.resumeWithException

/** The server answered with an error status. */
class ApiException(
    val status: Int,
    val code: String?,
    message: String,
    val retryAfterSeconds: Long? = null,
    /** The start of the error body as text, for the few endpoints with a richer one (409 of the progress PUT). */
    val body: String = "",
) : Exception(message) {
    val isUnauthorized get() = status == 401

    /** The server was restored from an older copy and takes nothing from this phone before the next sync (ADR 0038). */
    val isRestored get() = status == 412
}

/** The answer to a progress PUT: stored, or refused because the server keeps a newer position. */
sealed interface PutProgressResult {
    data class Saved(
        val info: ProgressInfoDto,
    ) : PutProgressResult

    data class Stale(
        val current: ProgressInfoDto,
    ) : PutProgressResult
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
    /** What is known about reaching the server: while it was just unreachable, reads fail at once. */
    private val reachability: Reachability? = null,
    /** The `server_time` this login synced from last, 0 for none: every write says it (ADR 0038). */
    private val synced: suspend () -> Long = { 0 },
    /** The server refused a write because it was restored from an older copy. */
    private val onRestored: () -> Unit = {},
    private val maxAnswerBytes: Long = MAX_ANSWER_BYTES,
) {
    /** Also the probe of [Reachability], so it is tried even while other reads fail at once. */
    suspend fun info(): ServerInfoDto = get(Endpoints.info, ServerInfoDto.serializer(), always = true)

    suspend fun login(
        username: String,
        password: String,
        deviceName: String?,
    ): LoginResponseDto =
        send(
            Endpoints.login,
            LoginResponseDto.serializer(),
            patient = true,
            body = json.encodeToString(LoginRequestDto.serializer(), LoginRequestDto(username, password, deviceName)),
        )

    /** Succeeds while the invite [code] can be used; a 404 once it cannot (ADR 0021). */
    suspend fun checkInvite(code: String): InviteCheckDto =
        send(
            Endpoints.checkInvite,
            InviteCheckDto.serializer(),
            body = json.encodeToString(InviteCodeRequestDto.serializer(), InviteCodeRequestDto(code)),
        )

    /** Creates the account an invite is good for and signs it in, like [login]. */
    suspend fun redeemInvite(
        code: String,
        username: String,
        password: String,
        deviceName: String?,
    ): LoginResponseDto =
        send(
            Endpoints.redeemInvite,
            LoginResponseDto.serializer(),
            patient = true,
            body =
                json.encodeToString(
                    RedeemInviteRequestDto.serializer(),
                    RedeemInviteRequestDto(code, username, password, deviceName),
                ),
        )

    suspend fun logout() {
        execute(request(Endpoints.logout, body = "")) { }
    }

    suspend fun me(): UserInfoDto = get(Endpoints.me, UserInfoDto.serializer())

    suspend fun listWorks(
        limit: Int,
        offset: Int,
        query: String?,
        /** The server's filter language; null: no filter. */
        filter: JsonObject? = null,
        includeHidden: Boolean = false,
        /** `sort`; null: by title. */
        sort: String? = null,
    ): WorkPageDto =
        get(
            Endpoints.listWorks,
            WorkPageDto.serializer(),
            query =
                buildMap {
                    put("limit", limit.toString())
                    put("offset", offset.toString())
                    if (!query.isNullOrBlank()) put("q", query.trim())
                    if (filter != null) put("filter", filter.toString())
                    if (includeHidden) put("include_hidden", "true")
                    if (sort != null) put("sort", sort)
                },
        )

    /** Books and series in one list (ADR 0034); [listWorks] otherwise. */
    suspend fun listLibrary(
        limit: Int,
        offset: Int,
        query: String?,
        filter: JsonObject? = null,
        includeHidden: Boolean = false,
        sort: String? = null,
    ): LibraryPageDto =
        get(
            Endpoints.listLibrary,
            LibraryPageDto.serializer(),
            query =
                buildMap {
                    put("limit", limit.toString())
                    put("offset", offset.toString())
                    if (!query.isNullOrBlank()) put("q", query.trim())
                    if (filter != null) put("filter", filter.toString())
                    if (includeHidden) put("include_hidden", "true")
                    if (sort != null) put("sort", sort)
                },
        )

    /** Every book [listLibrary] stands for, in the order of its cards, a series' in reading order. */
    suspend fun libraryIds(
        query: String?,
        filter: JsonObject?,
        includeHidden: Boolean,
        sort: String?,
    ): IdListDto =
        get(
            Endpoints.listLibraryIds,
            IdListDto.serializer(),
            query =
                buildMap {
                    if (!query.isNullOrBlank()) put("q", query.trim())
                    if (filter != null) put("filter", filter.toString())
                    if (includeHidden) put("include_hidden", "true")
                    if (sort != null) put("sort", sort)
                },
        )

    suspend fun facets(tagQuery: String? = null): FacetsDto =
        get(
            Endpoints.getFacets,
            FacetsDto.serializer(),
            query = if (tagQuery.isNullOrBlank()) emptyMap() else mapOf("tag_q" to tagQuery.trim()),
        )

    /** Corrects what a book is about (ADR 0036): `genres`, `tags` and `unlock` only, for who may identify. */
    suspend fun updateWorkAbout(
        id: Long,
        fields: JsonObject,
    ): WorkDetailDto = send(Endpoints.updateWork, WorkDetailDto.serializer(), body = fields.toString(), pathArgs = idArg(id))

    suspend fun work(id: Long): WorkDetailDto = get(Endpoints.getWork, WorkDetailDto.serializer(), pathArgs = mapOf("id" to id.toString()))

    // ---- identify (ADR 0022) ----

    /** The candidates stored for a work by the automatic match. */
    suspend fun workMatch(id: Long): WorkMatchDto = get(Endpoints.getWorkMatch, WorkMatchDto.serializer(), pathArgs = idArg(id))

    /** Searches the providers; a blank value uses the work's own. */
    suspend fun searchCandidates(
        id: Long,
        title: String,
        author: String,
        isbn: String,
    ): CandidateListDto =
        get(
            Endpoints.searchCandidates,
            CandidateListDto.serializer(),
            patient = true,
            pathArgs = idArg(id),
            query =
                buildMap {
                    if (title.isNotBlank()) put("q", title.trim())
                    if (author.isNotBlank()) put("author", author.trim())
                    if (isbn.isNotBlank()) put("isbn", isbn.trim())
                },
        )

    /** Applies a candidate; the work as it is now. */
    suspend fun applyCandidate(
        id: Long,
        provider: String,
        externalId: String,
    ): WorkDetailDto =
        send(
            Endpoints.applyCandidate,
            WorkDetailDto.serializer(),
            patient = true,
            body = json.encodeToString(ApplyRequestDto.serializer(), ApplyRequestDto(provider, externalId)),
            pathArgs = idArg(id),
        )

    /** Says that the work has no match. */
    suspend fun markNoMatch(id: Long) = sendNoContent(Endpoints.markNoMatch, pathArgs = idArg(id), body = "")

    /**
     * Where the image of a candidate is, from its `cover_url`: only ever this server's candidate cover route, so that
     * an answer cannot send the app (and its token) anywhere else.
     */
    fun candidateCoverUrl(coverUrl: String): HttpUrl? =
        coverUrl
            .takeIf { it.startsWith(Endpoints.getCandidateCover.path + "?") }
            ?.let { baseUrl.resolve(it.trimStart('/')) }

    suspend fun continueReading(
        limit: Int,
        includeHidden: Boolean = false,
    ): List<ContinueEntryDto> =
        get(
            Endpoints.listContinue,
            ListSerializer(ContinueEntryDto.serializer()),
            query = buildMap {
                put("limit", limit.toString())
                if (includeHidden) put("include_hidden", "true")
            },
        )

    suspend fun item(id: Long): ItemDetailDto = get(Endpoints.getItem, ItemDetailDto.serializer(), pathArgs = idArg(id))

    /** The file this account may see that has this content [fingerprint] (ADR 0024), or null. */
    suspend fun itemByFingerprint(fingerprint: String): FingerprintMatchDto? =
        try {
            get(Endpoints.getItemByFingerprint, FingerprintMatchDto.serializer(), pathArgs = mapOf("fingerprint" to fingerprint))
        } catch (e: ApiException) {
            // Also what an older server without the route answers.
            if (e.status != 404) throw e
            null
        }

    suspend fun itemFiles(id: Long): List<FileDto> =
        get(Endpoints.listItemFiles, ListSerializer(FileDto.serializer()), pathArgs = idArg(id))

    // ---- the trash (ADR 0030) ----

    suspend fun deletedItems(itemIds: List<Long>): DeletedItemsDto =
        send(
            Endpoints.findDeletedItems,
            DeletedItemsDto.serializer(),
            body = json.encodeToString(DeletedItemsRequestDto.serializer(), DeletedItemsRequestDto(itemIds)),
        )

    suspend fun itemAnnotations(id: Long): List<BookmarkInfoDto> =
        get(Endpoints.listItemAnnotations, ListSerializer(BookmarkInfoDto.serializer()), pathArgs = idArg(id))

    /** Moves the files of these items to the trash: all of them or none. */
    suspend fun deleteItems(itemIds: List<Long>): TrashListDto =
        send(
            Endpoints.deleteItems,
            TrashListDto.serializer(),
            patient = true,
            body = json.encodeToString(DeleteItemsRequestDto.serializer(), DeleteItemsRequestDto(itemIds)),
        )

    suspend fun trash(): TrashListDto = get(Endpoints.listTrash, TrashListDto.serializer())

    suspend fun restoreTrashEntry(id: Long): RestoredEntryDto =
        execute(request(Endpoints.restoreTrashEntry, idArg(id), body = ""), client.forTransfers()) {
            decode(it, RestoredEntryDto.serializer())
        }

    suspend fun deleteTrashEntry(id: Long) = sendNoContent(Endpoints.deleteTrashEntry, pathArgs = idArg(id))

    /** Deleting many files takes a while. */
    suspend fun emptyTrash(): EmptiedTrashDto =
        execute(request(Endpoints.emptyTrash), client.forTransfers()) { decode(it, EmptiedTrashDto.serializer()) }

    /**
     * The map of a work's ebook and audiobook, of the pair with [itemId] (ADR 0040). [known]: the `ETag` of the one that is
     * kept here; with an anchor for each sentence a map is some hundred KB, and is not sent again while it is the same.
     */
    suspend fun inStep(
        workId: Long,
        itemId: Long,
        known: String? = null,
    ): InStepAnswer =
        if (reachability?.failsFast() == true) {
            throw ServerUnreachableException("The server could not be reached just now")
        } else {
            val asked = request(Endpoints.inStep, idArg(workId), mapOf("item" to itemId.toString()))
            val request = if (known == null) asked else asked.newBuilder().header("If-None-Match", known).build()
            call(request, client) { response ->
                response.use {
                    when (it.code) {
                        304 -> {
                            InStepAnswer.Unchanged
                        }

                        // Most books have no map: the answer is then empty.
                        204 -> {
                            InStepAnswer.None
                        }

                        // No such book any more or not this item's, and what an older server without the route answers.
                        404 -> {
                            InStepAnswer.NotFound
                        }

                        else -> {
                            if (!it.isSuccessful) throw errorOf(it)
                            val text = textOf(it)
                            InStepAnswer.Found(decode(it, InStepDto.serializer(), text), text, it.header("ETag"))
                        }
                    }
                }
            }
        }

    /**
     * The sentences of the pair with [itemId] (ADR 0040, level 2): of one [chapter], or the whole book. Null when there
     * is no such list.
     */
    suspend fun sentences(
        workId: Long,
        itemId: Long,
        chapter: Int? = null,
    ): SentencesDto? =
        if (reachability?.failsFast() == true) {
            throw ServerUnreachableException("The server could not be reached just now")
        } else {
            val query = mapOf("item" to itemId.toString()) + listOfNotNull(chapter?.let { "chapter" to it.toString() })
            try {
                // The whole list can be a megabyte.
                val client = if (chapter == null) client.forTransfers() else client
                execute(request(Endpoints.inStepSentences, idArg(workId), query), client) {
                    if (it.code == 204) null else decode(it, SentencesDto.serializer())
                }
            } catch (e: ApiException) {
                if (e.status != 404) throw e
                null
            }
        }

    // ---- preparing a book for following the voice (admins) ----

    suspend fun voiceModels(): List<VoiceModelDto> = get(Endpoints.listVoiceModels, ListSerializer(VoiceModelDto.serializer()))

    /** [language] comes from the server's own list, and goes into a path. */
    private fun languageArg(language: String): Map<String, String> {
        require(LANGUAGE_CODE.matches(language)) { "not a language code" }
        return mapOf("language" to language)
    }

    suspend fun installVoiceModel(language: String) {
        execute(request(Endpoints.installVoiceModel, languageArg(language), body = "")) { }
    }

    suspend fun removeVoiceModel(language: String) = sendNoContent(Endpoints.removeVoiceModel, languageArg(language))

    /** Null from a server without the route, and for a book that is gone. */
    suspend fun alignment(workId: Long): AlignmentDto? =
        try {
            get(Endpoints.getAlignment, AlignmentDto.serializer(), pathArgs = idArg(workId))
        } catch (e: ApiException) {
            if (e.status != 404) throw e
            null
        }

    suspend fun startAlignment(workId: Long) {
        execute(request(Endpoints.startAlignment, idArg(workId), body = "")) { }
    }

    suspend fun acceptAlignment(workId: Long) {
        execute(request(Endpoints.acceptAlignment, idArg(workId), body = "")) { }
    }

    suspend fun removeAlignment(workId: Long) = sendNoContent(Endpoints.removeAlignment, idArg(workId))

    suspend fun chapters(id: Long): List<ChapterDto> =
        get(Endpoints.listItemChapters, ListSerializer(ChapterDto.serializer()), pathArgs = idArg(id))

    suspend fun pages(id: Long): PagesResponseDto = get(Endpoints.listItemPages, PagesResponseDto.serializer(), pathArgs = idArg(id))

    /** Hides page [index] in every comic of the series with the same picture; [dryRun] only says how many. */
    suspend fun hidePage(
        itemId: Long,
        index: Int,
        dryRun: Boolean = false,
    ): PageChangeDto =
        send(
            Endpoints.hideItemPage,
            PageChangeDto.serializer(),
            "{}",
            pageArgs(itemId, index),
            query = if (dryRun) mapOf("dry_run" to "true") else emptyMap(),
        )

    suspend fun showPage(
        itemId: Long,
        index: Int,
    ): PageChangeDto = send(Endpoints.showItemPage, PageChangeDto.serializer(), "{}", pageArgs(itemId, index))

    suspend fun repeatedPages(seriesId: Long): RepeatedPagesDto =
        get(Endpoints.getRepeatedPages, RepeatedPagesDto.serializer(), pathArgs = idArg(seriesId), patient = true)

    private fun pageArgs(
        itemId: Long,
        index: Int,
    ) = mapOf("id" to itemId.toString(), "index" to index.toString())

    /** The saved position of an item, or null when there is none yet. */
    suspend fun progress(id: Long): ProgressInfoDto? =
        get(Endpoints.getProgress, ProgressInfoDto.serializer().nullable, pathArgs = idArg(id))

    /**
     * Stores a position. A `409` (the server keeps a newer one) is not an error: it comes back as
     * [PutProgressResult.Stale] with the row the server keeps.
     */
    suspend fun putProgress(
        id: Long,
        body: PutProgressRequestDto,
    ): PutProgressResult =
        try {
            PutProgressResult.Saved(
                send(
                    Endpoints.putProgress,
                    ProgressInfoDto.serializer(),
                    body = json.encodeToString(PutProgressRequestDto.serializer(), body),
                    pathArgs = idArg(id),
                ),
            )
        } catch (e: ApiException) {
            if (e.status != 409) throw e
            val conflict =
                try {
                    json.decodeFromString(ProgressConflictDto.serializer(), e.body)
                } catch (_: SerializationException) {
                    throw BadResponseException("Unexpected answer from the server", e)
                }
            PutProgressResult.Stale(conflict.current)
        }

    /** One chunk of listening time. The same [ListeningRequestDto.clientId] is never counted twice. */
    suspend fun addListening(
        id: Long,
        body: ListeningRequestDto,
    ): ListeningInfoDto =
        send(
            Endpoints.addListening,
            ListeningInfoDto.serializer(),
            body = json.encodeToString(ListeningRequestDto.serializer(), body),
            pathArgs = idArg(id),
        )

    /** One chunk of reading time, counted once by its [ReadingRequestDto.clientId]. */
    suspend fun addReading(
        id: Long,
        body: ReadingRequestDto,
    ): ReadingInfoDto =
        send(
            Endpoints.addReading,
            ReadingInfoDto.serializer(),
            body = json.encodeToString(ReadingRequestDto.serializer(), body),
            pathArgs = idArg(id),
        )

    suspend fun activity(
        year: Int,
        tzOffsetMinutes: Int,
    ): ActivityInfoDto =
        get(
            Endpoints.getMyActivity,
            ActivityInfoDto.serializer(),
            query = mapOf("year" to year.toString(), "tz_offset_minutes" to tzOffsetMinutes.toString()),
        )

    suspend fun series(
        limit: Int,
        offset: Int,
        query: String?,
        includeHidden: Boolean = false,
        sort: String? = null,
    ): SeriesPageDto =
        get(
            Endpoints.listSeries,
            SeriesPageDto.serializer(),
            query =
                buildMap {
                    put("limit", limit.toString())
                    put("offset", offset.toString())
                    if (!query.isNullOrBlank()) put("q", query.trim())
                    if (includeHidden) put("include_hidden", "true")
                    if (sort != null) put("sort", sort)
                },
        )

    suspend fun seriesDetail(id: Long): SeriesDetailDto = get(Endpoints.getSeries, SeriesDetailDto.serializer(), pathArgs = idArg(id))

    /** The URL of page [index] (0-based, as the server numbers it); [maxWidthPx] <= 0 asks for the original. */
    fun pageUrl(
        itemId: Long,
        index: Int,
        maxWidthPx: Int,
    ): HttpUrl =
        resolve(
            Endpoints.getItemPage.path
                .replace("{id}", itemId.toString())
                .replace("{index}", index.toString()),
            if (maxWidthPx > 0) mapOf("width" to maxWidthPx.coerceAtMost(MAX_PAGE_WIDTH).toString()) else emptyMap(),
        )

    /** Where the bytes of a file are (Range requests work). Server-relative `content_url`s are resolved too. */
    fun fileUrl(fileId: Long): HttpUrl = resolve(Endpoints.getFileContent.path.replace("{id}", fileId.toString()))

    suspend fun devices(): List<DeviceInfoDto> = get(Endpoints.listDevices, ListSerializer(DeviceInfoDto.serializer()))

    /** A client for the bytes of [fileUrl] in parts: the app's own, with the patient timeouts of a transfer. */
    fun transfers(): OkHttpClient = client.forTransfers()

    /**
     * Downloads a file into [destination] (written to a sibling `.part` file first, then renamed, so a
     * failed download never leaves a half book). With [ifNoneMatch] the server may answer
     * `304`: [FileDownload.notModified], and [destination] is left alone. Runs on the app's own client
     * (guard, token, user agent) with the patient timeouts of [forTransfers].
     */
    suspend fun downloadFile(
        fileId: Long,
        destination: File,
        ifNoneMatch: String? = null,
        onProgress: (bytes: Long, total: Long) -> Unit = { _, _ -> },
    ): FileDownload =
        download(Endpoints.getFileContent.path.replace("{id}", fileId.toString()), destination, ifNoneMatch, Long.MAX_VALUE, onProgress)

    private suspend fun download(
        path: String,
        destination: File,
        ifNoneMatch: String?,
        maxBytes: Long,
        onProgress: (bytes: Long, total: Long) -> Unit,
    ): FileDownload = downloadUrl(resolveOnBase(baseUrl, path), destination, ifNoneMatch, maxBytes, onProgress)

    private suspend fun downloadUrl(
        url: HttpUrl,
        destination: File,
        ifNoneMatch: String?,
        maxBytes: Long,
        onProgress: (bytes: Long, total: Long) -> Unit,
    ): FileDownload {
        val builder =
            Request
                .Builder()
                .url(url)
                .header("Accept", "*/*")
        // Read back from a file: one that was damaged is no ETag, and nothing to send.
        val known = ifNoneMatch?.takeIf(::isHeaderText)
        if (known != null) builder.header("If-None-Match", known)
        val response = open(builder.get().build(), client.forTransfers(), accept304 = known != null)
        return response.use {
            if (it.code == 304) return@use FileDownload(notModified = true, etag = known)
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
                                // The response is being read by hand: cancelling has to be noticed here.
                                ensureActive()
                                val n = input.read(buffer)
                                if (n < 0) break
                                done += n
                                if (done > maxBytes) throw IOException("The file is larger than $maxBytes bytes.")
                                output.write(buffer, 0, n)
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

    // ---- reader 2 (ADR 0020) ----

    suspend fun createAnnotation(
        itemId: Long,
        body: CreateAnnotationRequestDto,
    ): BookmarkInfoDto =
        send(
            Endpoints.createAnnotation,
            BookmarkInfoDto.serializer(),
            body = json.encodeToString(CreateAnnotationRequestDto.serializer(), body),
            pathArgs = idArg(itemId),
        )

    /** [fields] hold only what changes; `JsonNull` clears the note (see [PatchFields.annotation]). */
    suspend fun updateAnnotation(
        id: String,
        fields: JsonObject,
    ): BookmarkInfoDto = send(Endpoints.updateAnnotation, BookmarkInfoDto.serializer(), body = fields.toString(), pathArgs = idArg(id))

    suspend fun deleteAnnotation(id: String) = sendNoContent(Endpoints.deleteAnnotation, pathArgs = idArg(id))

    /** The server's Markdown of the user's annotations of a work, written to [destination]. */
    suspend fun exportAnnotations(
        workId: Long,
        destination: File,
    ) {
        download(Endpoints.exportAnnotations.path.replace("{id}", workId.toString()), destination, null, MAX_EXPORT_BYTES) { _, _ -> }
    }

    suspend fun dictionaries(): List<DictionaryInfoDto> =
        get(Endpoints.listDictionaries, ListSerializer(DictionaryInfoDto.serializer()))

    /** The dictionary of [lang] as one SQLite file; [lang] must be a plain language code. */
    suspend fun downloadDictionary(
        lang: String,
        destination: File,
        ifNoneMatch: String? = null,
        onProgress: (bytes: Long, total: Long) -> Unit = { _, _ -> },
    ): FileDownload {
        require(LANGUAGE_CODE.matches(lang)) { "not a language code" }
        val path = Endpoints.getDictionaryFile.path.replace("{lang}", lang)
        return download(path, destination, ifNoneMatch, MAX_DICTIONARY_BYTES, onProgress)
    }

    // ---- phase 7: pulling the changes feeds ----

    /** Reviews, reads, folders, hidden works and bookmarks changed at or after [since] (unix seconds). */
    suspend fun changes(since: Long): ChangesInfoDto =
        get(Endpoints.getMyChanges, ChangesInfoDto.serializer(), query = mapOf("since" to since.toString()), patient = true)

    /** The positions the server stored at or after [since]. */
    suspend fun progressSince(since: Long): ProgressSyncDto =
        get(Endpoints.listProgress, ProgressSyncDto.serializer(), query = mapOf("since" to since.toString()), patient = true)

    /** The account's settings (ADR 0025). */
    suspend fun settings(): AccountSettingsDto = get(Endpoints.getMySettings, AccountSettingsDto.serializer())

    // ---- words and fonts (ADR 0039) ----

    suspend fun words(
        q: String?,
        known: Boolean?,
        limit: Int,
        offset: Int,
    ): WordPageDto {
        val query =
            buildMap {
                if (!q.isNullOrBlank()) put("q", q)
                if (known != null) put("known", known.toString())
                put("limit", limit.toString())
                put("offset", offset.toString())
            }
        return get(Endpoints.listMyWords, WordPageDto.serializer(), query = query)
    }

    suspend fun createWord(body: CreateWordRequestDto): WordDto =
        send(Endpoints.createMyWord, WordDto.serializer(), body = json.encodeToString(CreateWordRequestDto.serializer(), body))

    suspend fun updateWord(
        id: String,
        known: Boolean,
    ) = sendNoContent(
        Endpoints.updateMyWord,
        pathArgs = idArg(id),
        body = json.encodeToString(UpdateWordRequestDto.serializer(), UpdateWordRequestDto(known)),
    )

    suspend fun deleteWord(id: String) = sendNoContent(Endpoints.deleteMyWord, pathArgs = idArg(id))

    /** [format] is `csv` or `anki`. */
    suspend fun exportWords(
        format: String,
        destination: File,
    ) {
        val path = resolveOnBase(baseUrl, Endpoints.exportMyWords.path, mapOf("format" to format))
        downloadUrl(path, destination, null, MAX_EXPORT_BYTES) { _, _ -> }
    }

    suspend fun fonts(): List<FontDto> = get(Endpoints.listMyFonts, ListSerializer(FontDto.serializer()))

    /** A multipart upload of [file] as the field `file`, under [name]. */
    suspend fun uploadFont(
        file: File,
        name: String,
    ): FontDto {
        val body =
            MultipartBody
                .Builder()
                .setType(MultipartBody.FORM)
                .addFormDataPart("file", name, file.asRequestBody("application/octet-stream".toMediaType()))
                .build()
        val request =
            Request
                .Builder()
                .url(resolveOnBase(baseUrl, Endpoints.uploadMyFont.path))
                .header("Accept", "application/json")
                .post(body)
                .build()
        return execute(request, client.forTransfers()) { decode(it, FontDto.serializer()) }
    }

    suspend fun deleteFont(id: Long) = sendNoContent(Endpoints.deleteMyFont, pathArgs = idArg(id))

    suspend fun downloadFont(
        id: Long,
        destination: File,
        maxBytes: Long,
    ) {
        download(Endpoints.getMyFontFile.path.replace("{id}", id.toString()), destination, null, maxBytes) { _, _ -> }
    }

    // ---- the user's own data (what the outbox sends) ----

    /** [fields] hold only what changes (see [PatchFields.settings]). */
    suspend fun updateSettings(fields: JsonObject): AccountSettingsDto =
        send(Endpoints.updateMySettings, AccountSettingsDto.serializer(), body = fields.toString())

    suspend fun putReview(
        workId: Long,
        body: ReviewRequestDto,
    ): ReviewInfoDto =
        send(
            Endpoints.putMyReview,
            ReviewInfoDto.serializer(),
            body = json.encodeToString(ReviewRequestDto.serializer(), body),
            pathArgs = idArg(workId),
        )

    suspend fun deleteReview(workId: Long) = sendNoContent(Endpoints.deleteMyReview, pathArgs = idArg(workId))

    /** The user's reads of one work. */
    suspend fun workReads(workId: Long): List<ReadInfoDto> =
        get(Endpoints.listWorkReads, ListSerializer(ReadInfoDto.serializer()), pathArgs = idArg(workId))

    suspend fun createRead(
        workId: Long,
        body: CreateReadRequestDto,
    ): ReadInfoDto =
        send(
            Endpoints.createRead,
            ReadInfoDto.serializer(),
            body = json.encodeToString(CreateReadRequestDto.serializer(), body),
            pathArgs = idArg(workId),
        )

    /** [fields] hold only what changes; a `JsonNull` clears a date or the hint (see [PatchFields.read]). */
    suspend fun updateRead(
        readId: Long,
        fields: JsonObject,
    ): ReadInfoDto =
        send(Endpoints.updateRead, ReadInfoDto.serializer(), body = fields.toString(), pathArgs = idArg(readId))

    suspend fun deleteRead(readId: Long) = sendNoContent(Endpoints.deleteRead, pathArgs = idArg(readId))

    /** Every folder this user can see, their own and shared ones. */
    suspend fun collections(): List<CollectionInfoDto> = get(Endpoints.listCollections, ListSerializer(CollectionInfoDto.serializer()))

    suspend fun createCollection(body: CreateCollectionRequestDto): CollectionInfoDto =
        send(
            Endpoints.createCollection,
            CollectionInfoDto.serializer(),
            body = json.encodeToString(CreateCollectionRequestDto.serializer(), body),
        )

    suspend fun updateCollection(
        id: Long,
        fields: JsonObject,
    ): CollectionInfoDto = send(Endpoints.updateCollection, CollectionInfoDto.serializer(), body = fields.toString(), pathArgs = idArg(id))

    suspend fun deleteCollection(id: Long) = sendNoContent(Endpoints.deleteCollection, pathArgs = idArg(id))

    /** [parentId] null moves it to the top level. */
    suspend fun moveCollection(
        id: Long,
        parentId: Long?,
    ): CollectionInfoDto =
        send(
            Endpoints.moveCollection,
            CollectionInfoDto.serializer(),
            body = JsonObject(mapOf("parent_id" to (parentId?.let(::JsonPrimitive) ?: JsonNull))).toString(),
            pathArgs = idArg(id),
        )

    suspend fun setCollectionOrder(
        id: Long,
        workIds: List<Long>,
    ) = sendNoContent(
        Endpoints.setCollectionOrder,
        body = json.encodeToString(WorkIdsDto.serializer(), WorkIdsDto(workIds)),
        pathArgs = idArg(id),
    )

    suspend fun addCollectionWorks(
        id: Long,
        workIds: List<Long>,
    ): AddedWorksDto =
        send(
            Endpoints.addCollectionWorks,
            AddedWorksDto.serializer(),
            body = json.encodeToString(WorkIdsDto.serializer(), WorkIdsDto(workIds)),
            pathArgs = idArg(id),
        )

    suspend fun removeCollectionWork(
        id: Long,
        workId: Long,
    ) = sendNoContent(Endpoints.removeCollectionWork, pathArgs = mapOf("id" to id.toString(), "work_id" to workId.toString()))

    /** The works of a folder in its order, for the titles and covers (the membership itself comes with the changes feed). */
    suspend fun collectionWorks(
        id: Long,
        limit: Int,
        offset: Int,
        includeHidden: Boolean = true,
    ): WorkPageDto =
        get(
            Endpoints.listCollectionWorks,
            WorkPageDto.serializer(),
            pathArgs = idArg(id),
            query = buildMap {
                put("limit", limit.toString())
                put("offset", offset.toString())
                if (includeHidden) put("include_hidden", "true")
            },
        )

    suspend fun hideWorks(workIds: List<Long>): HideResponseDto =
        send(
            Endpoints.hideWorks,
            HideResponseDto.serializer(),
            body = json.encodeToString(HideRequestDto.serializer(), HideRequestDto(workIds)),
        )

    /** Unhides many works at once; those not hidden are ignored (ADR 0028). */
    suspend fun showWorks(workIds: List<Long>): ShowResponseDto =
        send(
            Endpoints.showWorks,
            ShowResponseDto.serializer(),
            body = json.encodeToString(HideRequestDto.serializer(), HideRequestDto(workIds)),
        )

    /** Every work the list of [listWorks] would give, in its order. */
    suspend fun workIds(
        query: String?,
        filter: JsonObject?,
        includeHidden: Boolean,
        sort: String?,
    ): IdListDto =
        get(
            Endpoints.listWorkIds,
            IdListDto.serializer(),
            query =
                buildMap {
                    if (!query.isNullOrBlank()) put("q", query.trim())
                    if (filter != null) put("filter", filter.toString())
                    if (includeHidden) put("include_hidden", "true")
                    if (sort != null) put("sort", sort)
                },
        )

    suspend fun seriesIds(
        query: String?,
        filter: JsonObject?,
        includeHidden: Boolean,
        sort: String?,
    ): IdListDto =
        get(
            Endpoints.listSeriesIds,
            IdListDto.serializer(),
            query =
                buildMap {
                    if (!query.isNullOrBlank()) put("q", query.trim())
                    if (filter != null) put("filter", filter.toString())
                    if (includeHidden) put("include_hidden", "true")
                    if (sort != null) put("sort", sort)
                },
        )

    /** The works of these series (at most 500), series by series in reading order. */
    suspend fun seriesWorks(
        seriesIds: List<Long>,
        includeHidden: Boolean,
    ): SeriesWorkIdsDto =
        send(
            Endpoints.listSeriesWorks,
            SeriesWorkIdsDto.serializer(),
            body = json.encodeToString(SeriesWorksRequestDto.serializer(), SeriesWorksRequestDto(seriesIds, includeHidden)),
        )

    suspend fun unhideWork(workId: Long) = sendNoContent(Endpoints.unhideWork, pathArgs = mapOf("work_id" to workId.toString()))

    // ---- similar books (ADR 0027) ----

    suspend fun similarBooks(workId: Long): SimilarBooksDto =
        get(Endpoints.similarWorks, SimilarBooksDto.serializer(), pathArgs = idArg(workId))

    /** Books like a whole series, without its own volumes; 404 on an older server. */
    suspend fun similarToSeries(seriesId: Long): SimilarBooksDto =
        get(Endpoints.similarToSeries, SimilarBooksDto.serializer(), pathArgs = idArg(seriesId))

    suspend fun recommendations(): RecommendationsDto = get(Endpoints.myRecommendations, RecommendationsDto.serializer())

    // ---- the libraries the user chose not to see ----

    suspend fun librarySummaries(): List<LibrarySummaryDto> =
        get(Endpoints.librarySummaries, ListSerializer(LibrarySummaryDto.serializer()))

    suspend fun myLibraries(): MyLibrariesDto = get(Endpoints.getMyLibraries, MyLibrariesDto.serializer())

    suspend fun setMyLibraries(hiddenLibraryIds: List<Long>): MyLibrariesDto =
        send(
            Endpoints.setMyLibraries,
            MyLibrariesDto.serializer(),
            body = json.encodeToString(MyLibrariesDto.serializer(), MyLibrariesDto(hiddenLibraryIds)),
        )

    suspend fun createBookmark(
        itemId: Long,
        body: CreateBookmarkRequestDto,
    ): BookmarkInfoDto =
        send(
            Endpoints.createItemBookmark,
            BookmarkInfoDto.serializer(),
            body = json.encodeToString(CreateBookmarkRequestDto.serializer(), body),
            pathArgs = idArg(itemId),
        )

    suspend fun updateBookmark(
        id: String,
        fields: JsonObject,
    ): BookmarkInfoDto = send(Endpoints.updateBookmark, BookmarkInfoDto.serializer(), body = fields.toString(), pathArgs = idArg(id))

    suspend fun deleteBookmark(id: String) = sendNoContent(Endpoints.deleteBookmark, pathArgs = idArg(id))

    // ---- the Journal and clippings (ADR 0023) ----

    suspend fun createClipping(
        itemId: Long,
        body: CreateClippingRequestDto,
    ): ClippingInfoDto =
        send(
            Endpoints.createClipping,
            ClippingInfoDto.serializer(),
            body = json.encodeToString(CreateClippingRequestDto.serializer(), body),
            pathArgs = idArg(itemId),
        )

    /** [fields] hold only what changes; `JsonNull` clears the note (see [PatchFields.clipping]). */
    suspend fun updateClipping(
        id: String,
        fields: JsonObject,
    ): ClippingInfoDto = send(Endpoints.updateClipping, ClippingInfoDto.serializer(), body = fields.toString(), pathArgs = idArg(id))

    suspend fun deleteClipping(id: String) = sendNoContent(Endpoints.deleteClipping, pathArgs = idArg(id))

    suspend fun myClippings(
        limit: Int,
        offset: Int,
    ): ClippingPageDto =
        get(
            Endpoints.listMyClippings,
            ClippingPageDto.serializer(),
            query = mapOf("limit" to limit.toString(), "offset" to offset.toString()),
        )

    suspend fun journal(
        limit: Int,
        offset: Int,
    ): JournalPageDto =
        get(
            Endpoints.getMyJournal,
            JournalPageDto.serializer(),
            query = mapOf("limit" to limit.toString(), "offset" to offset.toString()),
        )

    suspend fun journalSummary(
        year: Int,
        tzOffsetMinutes: Int,
    ): JournalSummaryDto =
        get(
            Endpoints.getJournalSummary,
            JournalSummaryDto.serializer(),
            query = mapOf("year" to year.toString(), "tz_offset_minutes" to tzOffsetMinutes.toString()),
        )

    suspend fun stats(
        year: Int,
        tzOffsetMinutes: Int,
    ): StatsInfoDto =
        get(
            Endpoints.getMyStats,
            StatsInfoDto.serializer(),
            query = mapOf("year" to year.toString(), "tz_offset_minutes" to tzOffsetMinutes.toString()),
        )

    suspend fun createPastReadReview(
        workId: Long,
        body: PastReadRequestDto,
    ): PastReadResponseDto =
        send(
            Endpoints.createPastReadReview,
            PastReadResponseDto.serializer(),
            body = json.encodeToString(PastReadRequestDto.serializer(), body),
            pathArgs = idArg(workId),
        )

    suspend fun putReadingGoal(
        year: Int,
        books: Long?,
    ): ReadingGoalDto =
        send(
            Endpoints.putReadingGoal,
            ReadingGoalDto.serializer(),
            body = json.encodeToString(ReadingGoalRequestDto.serializer(), ReadingGoalRequestDto(books)),
            pathArgs = mapOf("year" to year.toString()),
        )

    /** The server's Markdown of the whole journal (or one [year]), written to [destination]. */
    suspend fun exportJournal(
        year: Int?,
        destination: File,
    ) {
        val query = if (year != null) mapOf("year" to year.toString()) else emptyMap()
        val path = resolveOnBase(baseUrl, Endpoints.exportMyJournal.path, query)
        downloadUrl(path, destination, null, MAX_EXPORT_BYTES) { _, _ -> }
    }

    // ---- import of a reading history (ADR 0039) ----

    /** What importing [file] would do. */
    suspend fun previewImport(
        file: ByteArray,
        options: Map<String, String>,
    ): ImportPreviewDto = upload(Endpoints.previewImport, ImportPreviewDto.serializer(), file, options)

    suspend fun createImport(
        file: ByteArray,
        options: Map<String, String>,
    ): ImportResultDto = upload(Endpoints.createImport, ImportResultDto.serializer(), file, options)

    suspend fun imports(): List<ImportInfoDto> = get(Endpoints.listImports, ListSerializer(ImportInfoDto.serializer()))

    suspend fun undoImport(id: Long): ImportUndoneDto =
        execute(request(Endpoints.undoImport, idArg(id))) { decode(it, ImportUndoneDto.serializer()) }

    /** A CSV file as the body; the server takes its time over a long one. */
    private suspend fun <T> upload(
        endpoint: Endpoint,
        serializer: kotlinx.serialization.KSerializer<T>,
        file: ByteArray,
        query: Map<String, String>,
    ): T {
        require(query.keys.all { it in endpoint.query }) { "undeclared query parameter for ${endpoint.operationId}" }
        val request =
            Request
                .Builder()
                .url(resolveOnBase(baseUrl, endpoint.path, query))
                .header("Accept", "application/json")
                .method(endpoint.method, file.toRequestBody(CSV_MEDIA))
                .build()
        return execute(request, client.forTransfers()) { decode(it, serializer) }
    }

    private fun idArg(id: String) = mapOf("id" to id)

    /** An operation whose answer is `204` (or has no body worth reading). */
    private suspend fun sendNoContent(
        endpoint: Endpoint,
        pathArgs: Map<String, String> = emptyMap(),
        body: String? = null,
    ) {
        execute(request(endpoint, pathArgs, body = body)) { }
    }

    private fun idArg(id: Long) = mapOf("id" to id.toString())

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
        /** An answer that may take long to build (provider search, a first sync). */
        patient: Boolean = false,
        always: Boolean = false,
    ): T {
        if (!always && reachability?.failsFast() == true) throw ServerUnreachableException("The server could not be reached just now")
        return execute(request(endpoint, pathArgs, query), if (patient) client.forTransfers() else client) { decode(it, serializer) }
    }

    private suspend fun <T> send(
        endpoint: Endpoint,
        serializer: kotlinx.serialization.KSerializer<T>,
        body: String,
        pathArgs: Map<String, String> = emptyMap(),
        patient: Boolean = false,
        query: Map<String, String> = emptyMap(),
    ): T =
        execute(request(endpoint, pathArgs, query, body), if (patient) client.forTransfers() else client) { decode(it, serializer) }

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
            check(endpoint.method == "GET" || endpoint.method == "DELETE") { "body missing for ${endpoint.method}" }
            if (endpoint.method == "GET") builder.get().build() else builder.delete().build()
        } else {
            builder.method(endpoint.method, body.toRequestBody(JSON_MEDIA)).build()
        }
    }

    private fun <T> decode(
        response: Response,
        serializer: kotlinx.serialization.KSerializer<T>,
        text: String = textOf(response),
    ): T =
        try {
            json.decodeFromString(serializer, text)
        } catch (e: SerializationException) {
            throw unreadable(response, text, e)
        } catch (e: IllegalArgumentException) {
            throw unreadable(response, text, e)
        }

    /** All of an answer, which has to fit into memory: one without an end would end the app. */
    private fun textOf(response: Response): String {
        val source = response.body.source()
        if (source.request(maxAnswerBytes + 1)) throw BadResponseException("The answer of the server is too long")
        return response.body.string()
    }

    /**
     * JSON of another shape is a version mismatch. Anything that is not JSON is not our server answering, once signed
     * in; before that it is an address that is not a moreader server, which the sign-in screens say.
     */
    private fun unreadable(
        response: Response,
        text: String,
        cause: Exception,
    ): Exception {
        val start = text.trimStart()
        val isJson = (start.startsWith("{") || start.startsWith("[")) && runCatching { json.parseToJsonElement(text) }.isSuccess
        val signedIn = response.request.header("Authorization") != null
        return if (isJson || !signedIn) {
            BadResponseException("Unexpected answer from the server", cause)
        } else {
            ServerUnreachableException("The server cannot be reached (the answer is not its own)", cause)
        }
    }

    /**
     * The answer of [request] as [read] makes it. The body is read and parsed on OkHttp's thread, not the caller's:
     * the screens call from the main thread, where a list of books takes tens of milliseconds to parse and where
     * Android forbids reading from the network.
     */
    private suspend fun <T> execute(
        request: Request,
        callClient: OkHttpClient = client,
        read: (Response) -> T,
    ): T =
        call(request, callClient) { response ->
            response.use { if (it.isSuccessful) read(it) else throw errorOf(it) }
        }

    /** The answer with its body still to be read; the caller closes it. */
    private suspend fun open(
        request: Request,
        callClient: OkHttpClient,
        accept304: Boolean,
    ): Response =
        call(request, callClient) { response ->
            if (response.isSuccessful || (accept304 && response.code == 304)) response else response.use { throw errorOf(it) }
        }

    /** Runs the call without blocking a thread, cancelling it with the coroutine; [take] runs on OkHttp's thread. */
    private suspend fun <T> call(
        request: Request,
        callClient: OkHttpClient,
        take: (Response) -> T,
    ): T {
        val sent = if (request.method == "GET") request else dated(request)
        return suspendCancellableCoroutine { cont ->
            val call = callClient.newCall(sent)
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
                        val taken = runCatching { take(response) }
                        if (cont.isActive) cont.resumeWith(taken) else (taken.getOrNull() as? Response)?.close()
                    }
                },
            )
        }
    }

    /** A write names books by ids. A server that has since given them to others must know what it is told is old. */
    private suspend fun dated(request: Request): Request {
        val time = synced()
        return if (time > 0) request.newBuilder().header("moreader-synced", time.toString()).build() else request
    }

    private fun errorOf(response: Response): ApiException {
        val body = runCatching { textOf(response) }.getOrDefault("")
        val parsed = runCatching { json.decodeFromString(ErrorBodyDto.serializer(), body) }.getOrNull()
        if (response.code == 412) onRestored()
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
        val CSV_MEDIA = "text/csv".toMediaType()

        /** The server resizes to 1..4096 pixels. */
        const val MAX_PAGE_WIDTH = 4096
        const val MAX_ERROR_BODY = 64 * 1024

        const val MAX_EXPORT_BYTES = 32L * 1024 * 1024

        /** Far more than the first sync of somebody who marked every page, or the sentences of the longest book. */
        const val MAX_ANSWER_BYTES = 64L * 1024 * 1024
        const val MAX_DICTIONARY_BYTES = 4L * 1024 * 1024 * 1024
    }
}

/** Whether [text] can be the value of a request header (OkHttp throws at anything else). */
fun isHeaderText(text: String): Boolean = text.isNotEmpty() && text.all { it in ' '..'~' }

/** A language as dictionaries are named: `en`, `pt`, `pt-BR`, `zh-Hant`. It goes into a path and a file name. */
val LANGUAGE_CODE = Regex("[a-z]{2,3}(-[A-Za-z0-9]{2,8})?")

/** What the server says of the map of an ebook and its audiobook ([MoreaderApi.inStep]). */
sealed interface InStepAnswer {
    /** The two cannot be matched, or there is only one of them. */
    data object None : InStepAnswer

    /** No such book, or the item is not in it. */
    data object NotFound : InStepAnswer

    /** As the one whose `ETag` was sent. */
    data object Unchanged : InStepAnswer

    /** [text] is [map] as it came. */
    class Found(
        val map: InStepDto,
        val text: String,
        val etag: String?,
    ) : InStepAnswer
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
