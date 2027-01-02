package app.moreader.data.instep

import app.moreader.data.api.ApiException
import app.moreader.data.api.ApiJson
import app.moreader.data.api.BadResponseException
import app.moreader.data.api.InStepDto
import app.moreader.data.api.MoreaderApi
import app.moreader.data.api.SentencesDto
import app.moreader.data.phone.PhoneIds
import kotlinx.coroutines.Dispatchers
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
    val mapMadeAt: Long,
    val sentences: SentencesDto,
)

/**
 * Where the sentences come from: the server, chapter by chapter, and for a book whose ebook and audiobook are both
 * downloaded a file in the ebook download's folder, which is there without the server and goes with the download.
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
        val whole = keptOrFetched(map, online)
        if (whole != null) {
            val chapters = whole.chapters.associate { it.chapter to it.spoken() }
            return VoiceBook(map.audioItemId, map.toMap()) { chapters[it].orEmpty() }
        }
        if (!online) return null
        val workId = quietly { api.item(ebookId).workId }.value ?: return null
        return VoiceBook(map.audioItemId, map.toMap()) { index ->
            val answer = quietly { api.sentences(workId, ebookId, index) }
            if (answer.failed) {
                null
            } else {
                answer.value
                    ?.chapters
                    ?.firstOrNull { it.chapter == index }
                    ?.spoken()
                    .orEmpty()
            }
        }
    }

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

    private suspend fun keptOrFetched(
        map: InStepDto,
        online: Boolean,
    ): SentencesDto? {
        val folder = downloaded(map.ebookItemId) ?: return null
        if (downloaded(map.audioItemId) == null) return null
        val file = File(folder, FILE)
        val stored =
            withContext(Dispatchers.IO) { read(file) }
                ?.takeIf { it.sentences.ebookItemId == map.ebookItemId && it.sentences.audioItemId == map.audioItemId }
        // Without the server there is no telling whether it is old: it is what there is.
        if (stored != null && (!online || stored.mapMadeAt == map.madeAt)) return stored.sentences
        if (!online) return null
        val workId = quietly { api.item(map.ebookItemId).workId }.value ?: return null
        val fresh = quietly { api.sentences(workId, map.ebookItemId) }.value ?: return null
        withContext(Dispatchers.IO) { write(file, KeptSentences(map.madeAt, fresh)) }
        return fresh
    }

    private fun read(file: File): KeptSentences? =
        if (!file.isFile) {
            null
        } else {
            // A damaged file is as good as none: it is fetched again.
            runCatching { ApiJson.decodeFromString(KeptSentences.serializer(), file.readText()) }.getOrNull()
        }

    private fun write(
        file: File,
        kept: KeptSentences,
    ) {
        try {
            val part = File(file.path + ".part")
            part.writeText(ApiJson.encodeToString(KeptSentences.serializer(), kept))
            if (!part.renameTo(file)) part.delete()
        } catch (_: IOException) {
            // No space, or the download was removed meanwhile: the server still has the list.
        }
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
    }
}
