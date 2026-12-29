package app.moreader.ui.clippings

import android.graphics.Bitmap
import android.util.LruCache
import app.moreader.data.journal.Clipping
import app.moreader.data.journal.PageRect
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withContext
import kotlin.math.roundToInt

/** What a clipping card shows for a page or a region. */
sealed interface ClippingPicture {
    data class Ready(
        val bitmap: Bitmap,
    ) : ClippingPicture

    /** The page is in a book that is not on this phone: drawn only if the user asks for it to be loaded. */
    data object NotHere : ClippingPicture

    data object Unavailable : ClippingPicture
}

/**
 * The cut-out pictures of one app, bounded in bytes, and the gate on making them: a wall of clippings must not decode
 * every page at once. Cleared at sign-out.
 */
class PictureCache(
    maxBytes: Int = defaultBytes(),
    decodes: Int = MAX_DECODES,
) {
    private val cache =
        object : LruCache<String, Bitmap>(maxBytes) {
            override fun sizeOf(
                key: String,
                value: Bitmap,
            ): Int = value.byteCount
        }
    private val gate = Semaphore(decodes)

    operator fun get(key: String): Bitmap? = cache.get(key)

    fun put(
        key: String,
        picture: Bitmap,
    ) {
        cache.put(key, picture)
    }

    fun clear() = cache.evictAll()

    suspend fun <T> decoding(block: suspend () -> T): T = gate.withPermit { block() }

    private companion object {
        const val MAX_DECODES = 2
        const val MAX_BYTES = 24L * 1024 * 1024

        fun defaultBytes(): Int = minOf(Runtime.getRuntime().maxMemory() / 16, MAX_BYTES).toInt()
    }
}

/** The pictures of clippings, cut on the phone to the size of the card that shows them. */
class ClippingPictures(
    private val pages: PageBitmaps,
    private val cache: PictureCache,
) {
    /** [download]: the user asked for a book that is not on the phone to be fetched. */
    suspend fun load(
        clipping: Clipping,
        widthPx: Int,
        download: Boolean,
    ): ClippingPicture {
        val itemId = clipping.itemId ?: return ClippingPicture.Unavailable
        val kind = clipping.itemKind ?: return ClippingPicture.Unavailable
        val page = clipping.pageIndex ?: return ClippingPicture.Unavailable
        // Widths a little apart share a picture.
        val width = ((widthPx.coerceIn(1, MAX_WIDTH) + STEP - 1) / STEP * STEP)
        val key = "$itemId:$page:${clipping.rect}:$width"
        cache[key]?.let { return ClippingPicture.Ready(it) }
        if (!pages.isHere(itemId, kind)) {
            if (!download) return ClippingPicture.NotHere
            // Fetched before taking a turn to decode: a long download must not hold up the other cards.
            if (!pages.fetch(itemId, kind)) return ClippingPicture.Unavailable
        }
        return cache.decoding {
            cache[key]?.let { return@decoding ClippingPicture.Ready(it) }
            try {
                val full = pages.page(itemId, kind, page, pageWidth(clipping.rect, width))
                if (full == null) {
                    ClippingPicture.Unavailable
                } else {
                    // The cards ask from the main thread; scaling a page takes several frames.
                    val picture = withContext(Dispatchers.Default) { cropped(full, clipping.rect).atMost(width) }
                    cache.put(key, picture)
                    ClippingPicture.Ready(picture)
                }
            } catch (_: OutOfMemoryError) {
                cache.clear()
                ClippingPicture.Unavailable
            }
        }
    }

    private fun Bitmap.atMost(widest: Int): Bitmap =
        if (width <= widest) {
            this
        } else {
            Bitmap.createScaledBitmap(this, widest, (height.toLong() * widest / width).toInt().coerceAtLeast(1), true)
        }

    companion object {
        private const val STEP = 100
        private const val MAX_WIDTH = 1600
        private const val MAX_PAGE_WIDTH = 2048

        /** How wide to decode the page so that the region cut from it fills [width] pixels. */
        fun pageWidth(
            rect: PageRect?,
            width: Int,
        ): Int = (width / (rect?.w ?: 1.0).coerceAtLeast(0.01)).roundToInt().coerceIn(width, maxOf(width, MAX_PAGE_WIDTH))
    }
}
