package app.moreader.feature.comic

import android.content.Context
import android.graphics.Bitmap
import android.util.LruCache
import coil3.ImageLoader
import coil3.request.CachePolicy
import coil3.request.ImageRequest
import coil3.request.SuccessResult
import coil3.request.allowHardware
import coil3.size.Precision
import coil3.size.Scale
import coil3.toBitmap
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** What was seen on a small copy of a page: its shape, and what is left of it without its borders. */
internal data class PageLook(val aspect: Float?, val content: PageBox)

private const val SMALL_PX = 256

/** Looks at pages on small copies of them, off the main thread; what was seen is kept for as long as the app runs. */
internal object PageLooks {
    private val seen = LruCache<String, PageLook>(4000)

    fun known(key: String): PageLook? = seen.get(key)

    /** Null when the page cannot be had: nothing is kept then. */
    suspend fun look(context: Context, imageLoader: ImageLoader, model: Any, key: String): PageLook? {
        seen.get(key)?.let { return it }
        val request =
            ImageRequest.Builder(context)
                .data(model)
                .size(SMALL_PX, SMALL_PX)
                .precision(Precision.EXACT)
                .scale(Scale.FIT)
                .allowHardware(false)
                .memoryCachePolicy(CachePolicy.DISABLED)
                .build()
        val image = (imageLoader.execute(request) as? SuccessResult)?.image ?: return null
        if (image.width <= 0 || image.height <= 0) return null
        return withContext(Dispatchers.Default) { lookAt(image.toBitmap()) }.also { seen.put(key, it) }
    }

    private fun lookAt(bitmap: Bitmap): PageLook {
        val aspect = shapeOf(bitmap.width, bitmap.height)
        // A loader that did not make it small: do that here.
        val longest = maxOf(bitmap.width, bitmap.height)
        val small =
            if (longest <= SMALL_PX) {
                bitmap
            } else {
                val w = (bitmap.width * SMALL_PX / longest).coerceAtLeast(1)
                val h = (bitmap.height * SMALL_PX / longest).coerceAtLeast(1)
                Bitmap.createScaledBitmap(bitmap, w, h, true)
            }
        val pixels = IntArray(small.width * small.height)
        small.getPixels(pixels, 0, small.width, 0, 0, small.width, small.height)
        return PageLook(aspect, findContent(pixels, small.width, small.height))
    }
}
