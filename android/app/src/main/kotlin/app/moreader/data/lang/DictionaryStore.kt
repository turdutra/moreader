package app.moreader.data.lang

import android.database.sqlite.SQLiteException
import app.moreader.data.api.LANGUAGE_CODE
import app.moreader.data.api.MoreaderApi
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import java.io.File

/** A dictionary on the device. */
data class InstalledDictionary(
    val language: String,
    val bytes: Long,
)

/** The folder of the downloaded dictionaries, under the app's private files. */
object DictionaryFiles {
    fun dir(filesDir: File): File = File(filesDir, "dictionaries")

    /** Every dictionary of the device goes: they were fetched with an account that is leaving. */
    fun clear(filesDir: File) {
        dir(filesDir).deleteRecursively()
    }
}

/**
 * The downloaded dictionaries: one SQLite file per language, `<lang>.sqlite`, with the server's ETag beside it so a
 * later download only fetches a rebuilt one. Looks selections up in them, keeping each open file until it is
 * replaced or deleted.
 */
class LocalDictionaries(
    private val dir: File,
) : Dictionary {
    private val lock = Mutex()
    private val open = HashMap<String, LocalDictionary>()
    private val _installed = MutableStateFlow(scan())

    /** The languages with a dictionary on this device. */
    val installed: StateFlow<List<InstalledDictionary>> = _installed.asStateFlow()

    private fun file(language: String) = File(dir, "$language.sqlite")

    private fun etagFile(language: String) = File(dir, "$language.etag")

    private fun scan(): List<InstalledDictionary> =
        dir
            .listFiles()
            .orEmpty()
            .filter { it.name.endsWith(".sqlite") && LANGUAGE_CODE.matches(it.name.removeSuffix(".sqlite")) }
            .map { InstalledDictionary(it.name.removeSuffix(".sqlite"), it.length()) }
            .sortedBy { it.language }

    /**
     * Fetches (or updates) the dictionary of [language] from the server. A file that does not open as a dictionary is
     * thrown away and reported as false; the one already there stays.
     */
    suspend fun download(
        api: MoreaderApi,
        language: String,
        onProgress: (bytes: Long, total: Long) -> Unit = { _, _ -> },
    ): Boolean {
        require(LANGUAGE_CODE.matches(language))
        return withContext(Dispatchers.IO) {
            dir.mkdirs()
            val target = file(language)
            val staged = File(dir, "$language.download")
            try {
                // The server says "not modified" to the etag of a damaged file for ever, so that one goes first.
                lock.withLock { if (target.isFile && opened(language) == null) discard(language) }
                val etag = etagFile(language).takeIf { it.isFile && target.isFile }?.readText()
                val fetched = api.downloadDictionary(language, staged, etag, onProgress)
                if (fetched.notModified) return@withContext true
                val check = LocalDictionary.open(staged)
                val valid = check?.language == language
                check?.close()
                if (!valid) return@withContext false
                lock.withLock {
                    open.remove(language)?.close()
                    if (!staged.renameTo(target)) staged.copyTo(target, overwrite = true)
                    val newEtag = fetched.etag
                    if (newEtag != null) etagFile(language).writeText(newEtag) else etagFile(language).delete()
                }
                true
            } finally {
                staged.delete()
                _installed.value = scan()
            }
        }
    }

    suspend fun delete(language: String) =
        withContext(Dispatchers.IO) {
            lock.withLock {
                open.remove(language)?.close()
                file(language).delete()
                etagFile(language).delete()
            }
            _installed.value = scan()
        }

    /** Sign-out: closes everything and removes the folder. */
    suspend fun clear() =
        withContext(Dispatchers.IO) {
            lock.withLock {
                open.values.forEach { it.close() }
                open.clear()
                dir.deleteRecursively()
            }
            _installed.value = emptyList()
        }

    override suspend fun lookup(
        language: String,
        query: LookupQuery,
        target: String?,
    ): DictionaryAnswer? =
        withContext(Dispatchers.IO) {
            val code = primaryLanguage(language) ?: return@withContext null
            lock.withLock {
                val dictionary = opened(code)
                if (dictionary == null) {
                    if (file(code).isFile) discard(code)
                    return@withLock null
                }
                try {
                    dictionary.lookup(query, target)
                } catch (_: SQLiteException) {
                    discard(code)
                    null
                } catch (_: RuntimeException) {
                    null
                }
            }
        }

    /** The open dictionary of [language], or null when there is no file that opens as one. Under [lock]. */
    private fun opened(language: String): LocalDictionary? =
        open[language] ?: LocalDictionary.open(file(language))?.also { open[language] = it }

    /** A file that cannot be read counts as no dictionary, and is fetched whole the next time. Under [lock]. */
    private fun discard(language: String) {
        open.remove(language)?.close()
        file(language).delete()
        etagFile(language).delete()
        _installed.value = scan()
    }
}

/** `en` of `en-GB` or `EN`; null for text that is no language code. */
fun primaryLanguage(tag: String?): String? {
    val first = tag
        ?.trim()
        ?.substringBefore('-')
        ?.substringBefore('_')
        ?.lowercase() ?: return null
    val code = ISO_639_2[first] ?: first
    return code.takeIf { it.length in 2..3 && it.all { c -> c in 'a'..'z' } && it != "und" }
}

/** The three-letter codes some books carry, as the two-letter ones dictionaries and ML Kit use. */
private val ISO_639_2 =
    mapOf(
        "eng" to "en",
        "por" to "pt",
        "fra" to "fr",
        "fre" to "fr",
        "deu" to "de",
        "ger" to "de",
        "spa" to "es",
        "ita" to "it",
        "nld" to "nl",
        "dut" to "nl",
        "rus" to "ru",
        "jpn" to "ja",
        "zho" to "zh",
        "chi" to "zh",
        "pol" to "pl",
        "swe" to "sv",
        "nor" to "no",
        "dan" to "da",
        "fin" to "fi",
        "ces" to "cs",
        "cze" to "cs",
        "ell" to "el",
        "gre" to "el",
        "tur" to "tr",
        "ara" to "ar",
        "heb" to "he",
        "kor" to "ko",
        "hun" to "hu",
        "ron" to "ro",
        "rum" to "ro",
        "ukr" to "uk",
        "cat" to "ca",
        "tha" to "th",
        "lao" to "lo",
        "khm" to "km",
        "mya" to "my",
        "bur" to "my",
    )
