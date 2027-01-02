package app.moreader.data.account

import app.moreader.data.api.AccountSettingsDto
import app.moreader.data.api.ApiException
import app.moreader.data.api.ApiJson
import app.moreader.data.api.BadResponseException
import app.moreader.data.api.LibraryFilterDto
import app.moreader.data.api.MoreaderApi
import app.moreader.data.api.toDto
import app.moreader.data.library.LibraryFilter
import app.moreader.data.sync.OutboxKinds
import app.moreader.data.sync.SettingsPatchOp
import app.moreader.data.sync.SyncWriter
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import java.io.IOException

/** Where the account's settings take effect on this device. The values are the server's. */
interface DeviceSettings {
    /** `system`, `en` or `pt-BR`. */
    suspend fun language(value: String)

    /** `system`, `light` or `dark`. */
    suspend fun appearance(value: String)

    /** A language code. */
    suspend fun translationTarget(code: String)
}

/** A choice made on this device; null leaves a setting as it is. */
data class SettingsChange(
    val uiLanguage: String? = null,
    val appearance: String? = null,
    val translationTarget: String? = null,
    val dictionaries: List<String>? = null,
    val setupDone: Boolean? = null,
    val libraryFilter: LibraryFilter? = null,
    /** The server has shelves: the filter says its shelves and tags, also when there are none. */
    val shelved: Boolean = false,
    val librarySort: String? = null,
    val keepWords: Boolean? = null,
) {
    /** The body of `PATCH /me/settings`: only what changes. */
    fun toJson(): JsonObject =
        buildJsonObject {
            uiLanguage?.let { put("ui_language", JsonPrimitive(it)) }
            appearance?.let { put("appearance", JsonPrimitive(it)) }
            translationTarget?.let { put("translation_target", JsonPrimitive(it)) }
            dictionaries?.let { list -> put("dictionaries", JsonArray(list.map(::JsonPrimitive))) }
            setupDone?.let { put("setup_done", JsonPrimitive(it)) }
            librarySort?.let { put("library_sort", JsonPrimitive(it)) }
            keepWords?.let { put("keep_words", JsonPrimitive(it)) }
            libraryFilter?.let { put("library_filter", ApiJson.encodeToJsonElement(LibraryFilterDto.serializer(), it.toDto(shelved))) }
        }

    fun applyTo(settings: AccountSettingsDto) =
        settings.copy(
            uiLanguage = uiLanguage ?: settings.uiLanguage,
            appearance = appearance ?: settings.appearance,
            translationTarget = translationTarget ?: settings.translationTarget,
            dictionaries = dictionaries ?: settings.dictionaries,
            setupDone = setupDone ?: settings.setupDone,
            libraryFilter = libraryFilter?.toDto(shelved) ?: settings.libraryFilter,
            librarySort = librarySort ?: settings.librarySort,
            keepWords = keepWords ?: settings.keepWords,
        )
}

/** What was known when the server was asked: the cache, and how many choices had been made here. */
data class SettingsSnapshot(
    val settings: AccountSettingsDto?,
    val saves: Int,
)

/**
 * The settings of one account, offline first (ADR 0025). A choice made here is applied to the device, cached and
 * queued on the outbox. What the server says (at sign-in and with every sync) is applied only where it differs from
 * what was last seen, so that a choice made in the phone's own settings stays until the account changes.
 */
class AccountSettingsRepository(
    private val api: MoreaderApi,
    private val store: AccountSettingsStore,
    private val writer: SyncWriter,
    private val device: DeviceSettings,
    /** Whether a choice made here has not reached the server yet. */
    private val waiting: suspend () -> Boolean,
    private val onUnauthorized: () -> Unit = {},
) {
    private val serverId get() = writer.serverId
    private val userId get() = writer.userId
    private val mutex = Mutex()

    /** Choices made here since this login; guarded by [mutex]. */
    private var saves = 0

    /** Null until the server was asked at least once. */
    val settings: Flow<AccountSettingsDto?> = store.observe(serverId, userId)

    suspend fun current(): AccountSettingsDto? = store.get(serverId, userId)

    /** Taken before the server is asked, and given to [receive] with its answer. */
    suspend fun snapshot(): SettingsSnapshot = mutex.withLock { SettingsSnapshot(current(), saves) }

    /** Asks the server; false when it could not tell. */
    suspend fun refresh(): Boolean {
        val before = snapshot()
        return try {
            receive(api.settings(), before)
            true
        } catch (_: IOException) {
            false
        } catch (e: ApiException) {
            if (e.isUnauthorized) onUnauthorized()
            false
        } catch (_: BadResponseException) {
            false
        }
    }

    /**
     * Takes the server's settings. A choice made since [before], or one still waiting to be sent, is newer than this
     * answer; so is an answer that arrived meanwhile.
     */
    suspend fun receive(
        server: AccountSettingsDto,
        before: SettingsSnapshot,
    ) = mutex.withLock {
        val known = current()
        if (saves != before.saves || known != before.settings || waiting()) return@withLock
        server.uiLanguage?.takeIf { it != known?.uiLanguage }?.let { device.language(it) }
        server.appearance?.takeIf { it != known?.appearance }?.let { device.appearance(it) }
        server.translationTarget?.takeIf { it != known?.translationTarget }?.let { device.translationTarget(it) }
        store.put(serverId, userId, server)
    }

    /** A choice made on this device. */
    suspend fun save(change: SettingsChange) = mutex.withLock { saveLocked(change) }

    /** Adds [language] to the dictionaries wanted on every device, or takes it out. */
    suspend fun wantDictionary(
        language: String,
        wanted: Boolean,
    ) = mutex.withLock {
        // Without a known list, sending one would drop what other devices chose.
        val list = current()?.dictionaries ?: return@withLock
        val next = if (wanted) (list + language).distinct() else list - language
        if (next != list) saveLocked(SettingsChange(dictionaries = next))
    }

    /** The choices of this device before the first-login setup previewed others; kept until [forgetOriginals]. */
    suspend fun keepOriginals(now: SetupOriginals): SetupOriginals = store.keepOriginals(serverId, userId, now)

    suspend fun forgetOriginals() = store.forgetOriginals(serverId, userId)

    private suspend fun saveLocked(change: SettingsChange) {
        saves++
        current()?.let { store.put(serverId, userId, change.applyTo(it)) }
        writer.queue(OutboxKinds.SETTINGS_PATCH, SettingsPatchOp.serializer(), SettingsPatchOp(change.toJson()))
        change.uiLanguage?.let { device.language(it) }
        change.appearance?.let { device.appearance(it) }
        change.translationTarget?.let { device.translationTarget(it) }
    }
}
