package app.moreader.data.instep

import app.moreader.data.api.ApiException
import app.moreader.data.api.ApiJson
import app.moreader.data.api.BadResponseException
import app.moreader.data.api.InStepDto
import app.moreader.data.api.MoreaderApi
import app.moreader.data.api.SentenceChapterDto
import app.moreader.data.api.SentencesDto
import app.moreader.data.phone.PhoneIds
import app.moreader.marks.timed
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.serialization.Serializable
import java.io.File
import java.io.IOException

/** An ebook whose audiobook can be followed sentence by sentence (ADR 0040, level 2). */
class VoiceBook(
    val audioId: Long,
    val map: InStepMap,
    private val load: suspend (chapter: Int) -> List<Spoken>?,
) {
    /** The sentences of the chapter at [index] of the map: none, or null when they cannot be had now. */
    suspend fun chapter(index: Int): List<Spoken>? = if (index in map.chapters.indices) load(index) else emptyList()
}

interface VoiceSource {
    /** Null when the ebook [ebookId] has no level 2 map, or it cannot be had without the server. */
    suspend fun open(ebookId: Long): VoiceBook?
}

/** The whole list as it is kept beside a download, with the map it was made for. */
@Serializable
private data class KeptSentences(
    /** First in the file: [VoiceStore] looks at it without reading the rest. */
    val mapMadeAt: Long,
    val sentences: SentencesDto,
)

/**
 * Where the sentences come from: the server, chapter by chapter, and for a book whose ebook and audiobook are both
 * downloaded a file in the ebook download's folder, which is there without the server and goes with the download. Every
 * EPUB that is opened asks whether it can be listened to; its sentences are only read once somebody listens.
 */
class VoiceStore(
    private val api: MoreaderApi,
    private val maps: InStepStore,
    /** The folder of a complete download, or null. */
    private val downloaded: suspend (itemId: Long) -> File?,
    /** Where the folder of a download is, whether it is there or not. */
    private val folderOf: (itemId: Long) -> File,
) : VoiceSource {
    override suspend fun open(ebookId: Long): VoiceBook? {
        if (PhoneIds.isPhone(ebookId)) return null
        var online = true
        val map =
            quietly { maps.refresh(ebookId) }.let { answer ->
                if (answer.failed) {
                    online = false
                    maps.kept(ebookId)
                } else {
                    answer.value
                }
            }
        if (map == null || map.ebookItemId != ebookId || map.level < LEVEL) {
            // The server says there is none (any more): the list kept for it is of no use.
            if (online) forget(ebookId)
            return null
        }
        val file = keptOrFetched(map, online)
        if (file == null && !online) return null
        val sentences = Sentences(map, file)
        return VoiceBook(map.audioItemId, withContext(Dispatchers.Default) { map.toMap() }, sentences::chapter)
    }

    /** The sentences of a book that is open: from [file] when it is there, else from the server. */
    private inner class Sentences(
        private val map: InStepDto,
        private val file: File?,
    ) {
        private val reading = Mutex()
        private var whole: Map<Int, SentenceChapterDto>? = null
        private var unreadable = file == null

        suspend fun chapter(index: Int): List<Spoken>? {
            val kept = fromFile()
            if (kept != null) return withContext(Dispatchers.Default) { kept[index]?.spoken().orEmpty() }
            val answer = quietly { api.sentences(maps.workOf(map.ebookItemId), map.ebookItemId, index) }
            if (answer.failed) return null
            val chapter = answer.value?.chapters?.firstOrNull { it.chapter == index }
            return withContext(Dispatchers.Default) { chapter?.spoken().orEmpty() }
        }

        private suspend fun fromFile(): Map<Int, SentenceChapterDto>? =
            reading.withLock {
                if (whole == null && !unreadable) {
                    val read = timed({ "voice.list" }) { withContext(Dispatchers.IO) { file?.let(::read) } }?.takeIf { it.isOf(map) }
                    whole = read?.chapters?.associateBy { it.chapter }
                    unreadable = whole == null
                    // Damaged, or another book's: as good as none, and made anew the next time.
                    if (unreadable) forget(map.ebookItemId)
                }
                whole
            }
    }

    private fun SentencesDto.isOf(map: InStepDto) = ebookItemId == map.ebookItemId && audioItemId == map.audioItemId

    /** A download of [itemId] is complete: when both formats are, their list is kept. */
    suspend fun keep(itemId: Long) {
        val map = maps.kept(itemId) ?: return
        if (map.level >= LEVEL) keptOrFetched(map, online = true)
    }

    /** The download of [itemId] is gone. The ebook's folder, and the list in it, go with the ebook's own. */
    suspend fun removed(itemId: Long) {
        val map = maps.kept(itemId) ?: return
        if (map.audioItemId == itemId) forget(map.ebookItemId)
    }

    private suspend fun forget(ebookId: Long) =
        withContext(Dispatchers.IO) {
            File(folderOf(ebookId), FILE).delete()
        }

    /** The file with the list for [map], fetched when it is not there or is for another one; null: there is none to have. */
    private suspend fun keptOrFetched(
        map: InStepDto,
        online: Boolean,
    ): File? {
        val folder = downloaded(map.ebookItemId) ?: return null
        if (downloaded(map.audioItemId) == null) return null
        val file = File(folder, FILE)
        val stored = withContext(Dispatchers.IO) { madeAt(file) }
        // Without the server there is no telling whether it is old: it is what there is.
        if (stored != null && (!online || stored == map.madeAt)) return file
        if (!online) return null
        val fresh = quietly { api.sentences(maps.workOf(map.ebookItemId), map.ebookItemId) }.value ?: return null
        return file.takeIf { withContext(Dispatchers.IO) { write(file, KeptSentences(map.madeAt, fresh)) } }
    }

    /** Of which map the list in [file] is, from its first characters: the file of a long book is a megabyte. */
    private fun madeAt(file: File): Long? =
        try {
            val head = CharArray(HEAD)
            val read = if (file.isFile) file.reader().use { it.read(head) } else 0
            MADE_AT
                .find(String(head, 0, read.coerceAtLeast(0)))
                ?.groupValues
                ?.get(1)
                ?.toLongOrNull()
        } catch (_: IOException) {
            null
        }

    private fun read(file: File): SentencesDto? =
        // A damaged file is as good as none: it is fetched again.
        runCatching { ApiJson.decodeFromString(KeptSentences.serializer(), file.readText()).sentences }.getOrNull()

    /** False when it is not there now: no space, or the download was removed meanwhile. The server still has the list. */
    private fun write(
        file: File,
        kept: KeptSentences,
    ): Boolean =
        try {
            val part = File(file.path + ".part")
            part.writeText(ApiJson.encodeToString(KeptSentences.serializer(), kept))
            part.renameTo(file).also { if (!it) part.delete() }
        } catch (_: IOException) {
            false
        }

    private class Answer<T>(
        val value: T?,
        val failed: Boolean,
    )

    private suspend fun <T> quietly(ask: suspend () -> T): Answer<T> =
        try {
            Answer(ask(), failed = false)
        } catch (_: IOException) {
            Answer(null, failed = true)
        } catch (_: ApiException) {
            Answer(null, failed = true)
        } catch (_: BadResponseException) {
            Answer(null, failed = true)
        }

    companion object {
        const val FILE = "follow.json"
        private const val LEVEL = 2

        /** More than `{"mapMadeAt":1767312000` takes. */
        private const val HEAD = 64
        private val MADE_AT = Regex("\\{\\s*\"mapMadeAt\"\\s*:\\s*(\\d+)\\D")
    }
}
