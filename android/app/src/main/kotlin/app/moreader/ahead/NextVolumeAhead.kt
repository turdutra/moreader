package app.moreader.ahead

import android.util.Log
import app.moreader.comic.ApiPageSource
import app.moreader.comic.ComicSettingsStore
import app.moreader.data.api.MoreaderApi
import app.moreader.data.api.WorkDetailDto
import app.moreader.feature.comic.ComicSettings
import app.moreader.feature.comic.ComicWindow
import app.moreader.feature.comic.PageInfo
import app.moreader.feature.comic.PageSource
import app.moreader.feature.comic.firstImages
import app.moreader.marks.mark
import kotlinx.coroutines.CancellationException
import java.util.concurrent.ConcurrentHashMap

/** What is known of the next volume before it is opened. */
data class PreparedVolume(
    val work: WorkDetailDto,
    val pages: List<PageInfo>,
)

/**
 * Near the end of a volume the one that follows is made ready (ADR 0039 slice 8): its book, its page list and its first
 * pages in the reader's disk cache, so that "Next" opens at once. At most once for each; not on a metered network, nor
 * while data or battery is being saved (as [ContinueAhead]), nor offline. A downloaded volume needs nothing of this.
 */
class NextVolumeAhead(
    private val api: MoreaderApi,
    private val settings: ComicSettingsStore,
    private val allowed: () -> Boolean,
    private val onPhone: suspend (Long) -> Boolean,
    /** Brings an image to the disk. */
    private val fetch: (model: Any) -> Unit,
) {
    private val asked: MutableSet<Long> = ConcurrentHashMap.newKeySet()
    private val prepared = ConcurrentHashMap<Long, PreparedVolume>()

    /** What was made ready for [itemId], once: the next opening asks the server again. */
    fun take(itemId: Long): PreparedVolume? = prepared.remove(itemId)

    suspend fun prepare(
        workId: Long,
        itemId: Long,
        window: ComicWindow,
    ) {
        try {
            // Downloads first: what is on the phone opens at once as it is.
            if (onPhone(itemId) || !allowed() || !asked.add(itemId)) return
            val work = api.work(workId)
            val pages =
                api.pages(itemId).pages.map { PageInfo(index = it.index, name = it.name, width = it.width, height = it.height) }
            if (pages.isEmpty()) return
            prepared[itemId] = PreparedVolume(work, pages)
            val look: ComicSettings =
                settings.load(ComicSettingsStore.key(work.series?.id, work.id)) ?: settings.start(work.readingDirection)
            val source: PageSource = ApiPageSource(api, itemId)
            firstImages(source, look, pages.size, 1, window, PAGES, pages).forEach(fetch)
            mark { "ahead.next item=$itemId" }
        } catch (e: CancellationException) {
            asked.remove(itemId)
            throw e
        } catch (e: Exception) {
            // Nobody asked for this: the volume opens as ever. It may be tried again.
            asked.remove(itemId)
            Log.i("NextVolumeAhead", "not made ready: ${e.javaClass.simpleName}")
        }
    }

    private companion object {
        const val PAGES = 3
    }
}
