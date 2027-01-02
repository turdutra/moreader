package app.moreader.data.fonts

import android.util.Log
import app.moreader.data.api.ApiException
import app.moreader.data.api.ApiJson
import app.moreader.data.api.BadResponseException
import app.moreader.data.api.FontDto
import app.moreader.data.api.MoreaderApi
import app.moreader.data.db.JournalDao
import app.moreader.feature.reader.OwnFont
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.serialization.builtins.ListSerializer
import java.io.File
import java.io.IOException
import java.io.InputStream

/** Why a font was not added or deleted. */
enum class FontProblem { NotAFont, TooLarge, TooMany, Offline, Refused }

/**
 * The account's own fonts on this phone (ADR 0039): downloaded once into [dir], there offline, and gone with the account
 * (`filesDir/fonts` is wiped at sign-out).
 */
class FontRepository(
    private val dir: File,
    private val api: MoreaderApi,
    private val journal: JournalDao,
    private val serverId: Long,
    private val onUnauthorized: () -> Unit = {},
) {
    private val mutex = Mutex()
    private val index = File(dir, "fonts.json")
    private val _fonts = MutableStateFlow<List<OwnFont>?>(null)

    /** What is on this phone; null until it was read. */
    val fonts: StateFlow<List<OwnFont>?> = _fonts.asStateFlow()

    /** Whether the server takes fonts at all. */
    val available: Flow<Boolean> = journal.observeCache(serverId, FEATURE_KEY).map { it?.json == "true" }

    /** Reads what is on the phone. */
    suspend fun load(): List<OwnFont> = mutex.withLock { loadLocked() }

    private suspend fun loadLocked(): List<OwnFont> =
        _fonts.value ?: withContext(Dispatchers.IO) { onDisk(listed()) }.also { _fonts.value = it }

    private fun listed(): List<FontDto> =
        runCatching { ApiJson.decodeFromString(ListSerializer(FontDto.serializer()), index.readText()) }.getOrDefault(emptyList())

    private fun file(font: FontDto) = File(dir, "${font.id}.${font.format.lowercase()}")

    /** Those of [list] whose file is here, as the reader takes them. */
    private fun onDisk(list: List<FontDto>): List<OwnFont> =
        list.map { OwnFont(it.id.toString(), it.name, file(it)) }.filter { OwnFont.isSafe(it) && it.file.isFile }

    /** What the account has: new ones are downloaded, deleted ones removed. Quiet: what is here stays when it fails. */
    suspend fun refresh() {
        if (journal.cache(serverId, FEATURE_KEY)?.json != "true") return
        mutex.withLock {
            loadLocked()
            try {
                val server = api.fonts().take(MAX_FONTS)
                withContext(Dispatchers.IO) {
                    dir.mkdirs()
                    for (font in server) {
                        val target = file(font)
                        if (!OwnFont.isSafe(OwnFont(font.id.toString(), font.name, target)) || target.isFile) continue
                        api.downloadFont(font.id, target, MAX_FONT_BYTES)
                    }
                    write(server)
                    val kept = server.mapTo(HashSet()) { file(it).name }
                    dir.listFiles()?.filter { it.name != index.name && it.name !in kept }?.forEach { it.delete() }
                }
            } catch (_: IOException) {
                // What is here is used; the next time asks again.
            } catch (_: BadResponseException) {
                // Likewise.
            } catch (e: ApiException) {
                if (e.isUnauthorized) onUnauthorized()
            }
            _fonts.value = withContext(Dispatchers.IO) { onDisk(listed()) }
        }
    }

    private fun write(list: List<FontDto>) {
        dir.mkdirs()
        val part = File(dir, "${index.name}.part")
        part.writeText(ApiJson.encodeToString(ListSerializer(FontDto.serializer()), list))
        part.renameTo(index)
    }

    /** A file picked on the phone, sent to the account and kept. Null: done. */
    suspend fun add(
        name: String,
        open: () -> InputStream?,
    ): FontProblem? =
        mutex.withLock {
            loadLocked()
            if (listed().size >= MAX_FONTS) return@withLock FontProblem.TooMany
            withContext(Dispatchers.IO) {
                dir.mkdirs()
                val picked = File(dir, "picked.part")
                try {
                    val whole =
                        try {
                            (open() ?: return@withContext FontProblem.NotAFont).use { copyBounded(it, picked) }
                        } catch (e: RuntimeException) {
                            // The app the file is from may say no, or fail, in any way it likes.
                            Log.w("FontRepository", "the font cannot be read", e)
                            return@withContext FontProblem.NotAFont
                        }
                    if (!whole) return@withContext FontProblem.TooLarge
                    val kind = fontKind(picked) ?: return@withContext FontProblem.NotAFont
                    val stem = name.substringBeforeLast('.').ifBlank { "font" }
                    val made = api.uploadFont(picked, "$stem.$kind")
                    picked.renameTo(file(made))
                    write(listed() + made)
                    null
                } catch (_: IOException) {
                    FontProblem.Offline
                } catch (_: BadResponseException) {
                    FontProblem.Refused
                } catch (e: ApiException) {
                    if (e.isUnauthorized) onUnauthorized()
                    when (e.status) {
                        409 -> FontProblem.TooMany
                        413 -> FontProblem.TooLarge
                        415 -> FontProblem.NotAFont
                        else -> FontProblem.Refused
                    }
                } finally {
                    picked.delete()
                }
            }.also { _fonts.value = withContext(Dispatchers.IO) { onDisk(listed()) } }
        }

    /** Deletes it from the account, and then from this phone. Null: done. */
    suspend fun delete(ownId: String): FontProblem? =
        mutex.withLock {
            val id = ownId.toLongOrNull() ?: return@withLock FontProblem.Refused
            loadLocked()
            try {
                try {
                    api.deleteFont(id)
                } catch (e: ApiException) {
                    if (e.status != 404) throw e
                }
                withContext(Dispatchers.IO) {
                    val list = listed()
                    list.filter { it.id == id }.forEach { file(it).delete() }
                    write(list.filterNot { it.id == id })
                }
                null
            } catch (_: IOException) {
                FontProblem.Offline
            } catch (e: ApiException) {
                if (e.isUnauthorized) onUnauthorized()
                FontProblem.Refused
            }.also { _fonts.value = withContext(Dispatchers.IO) { onDisk(listed()) } }
        }

    companion object {
        const val FEATURE_KEY = "feature_fonts"

        /** In `filesDir`; one folder per server and user inside. */
        fun root(filesDir: File) = File(filesDir, "fonts")

        fun dir(
            filesDir: File,
            serverId: Long,
            userId: Long,
        ) = File(root(filesDir), "$serverId-$userId")

        /** Every account's fonts: at sign-out. */
        fun clear(filesDir: File) {
            root(filesDir).deleteRecursively()
        }
    }
}
