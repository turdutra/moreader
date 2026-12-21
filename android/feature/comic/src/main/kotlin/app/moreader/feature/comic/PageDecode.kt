package app.moreader.feature.comic

import coil3.size.Dimension
import coil3.size.Size
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.sqrt

/**
 * How big a page may be once decoded. A webtoon strip of 800x30000 pixels shown 1080 px wide would decode to
 * 1080x40500 ARGB_8888 = 175 MB: more than the canvas can draw ("trying to draw too large bitmap", ~100 MB)
 * and, with a few pages preloaded, more than the heap. Every request therefore carries a size whose
 * width x height x 4 bytes stays under [BUDGET_BYTES]; a bigger image is scaled down to fit (never up: the
 * request is `Precision.INEXACT`, so a page narrower than asked stays as narrow as it is).
 *
 * Scaling costs sharpness on very tall strips (an 800x30000 page decodes to about 480x18000); cutting such an
 * image into tiles that are decoded on demand would keep every pixel and is future work.
 */
internal object PageDecode {
    /** Largest decoded page: 32 MB, 8 megapixels. */
    const val BUDGET_BYTES = 32L * 1024 * 1024
    private const val BYTES_PER_PIXEL = 4

    /**
     * The decode size for a page to be shown at most [widthPx] wide (0: at its original size).
     * [page] is what the server measured, when it did (its width and height then give the exact aspect ratio).
     * Coil fits the image into this box without upscaling it.
     */
    fun size(widthPx: Int, page: PageInfo?, budgetBytes: Long = BUDGET_BYTES): Size {
        val maxPixels = max(1L, budgetBytes / BYTES_PER_PIXEL)
        val aspect = page?.aspectRatio
        val original = page?.takeIf { (it.width ?: 0) > 0 && (it.height ?: 0) > 0 }
        return when {
            widthPx > 0 && aspect != null -> fit(widthPx.toLong(), (widthPx / aspect).toLong().coerceAtLeast(1), maxPixels)
            // The shape is unknown: a box that is as wide as asked and as tall as the budget allows at that width.
            widthPx > 0 -> box(widthPx.toLong(), max(1L, maxPixels / widthPx), maxPixels)
            original != null -> fit(original.width!!.toLong(), original.height!!.toLong(), maxPixels)
            // Original size of an unmeasured page: a square box of the budget's area.
            else -> sqrt(maxPixels.toDouble()).toLong().let { box(it, it, maxPixels) }
        }
    }

    /** [w] x [h] if it fits the budget, else the same shape scaled down to it. */
    internal fun fit(w: Long, h: Long, maxPixels: Long): Size {
        if (w * h <= maxPixels) return box(w, h, maxPixels)
        val k = sqrt(maxPixels.toDouble() / (w.toDouble() * h))
        return box(floor(w * k).toLong().coerceAtLeast(1), floor(h * k).toLong().coerceAtLeast(1), maxPixels)
    }

    private fun box(w: Long, h: Long, maxPixels: Long): Size {
        check(w * h <= maxPixels || w <= 1 || h <= 1) { "box ${w}x$h is over the budget" }
        return Size(Dimension.Pixels(w.coerceAtMost(Int.MAX_VALUE.toLong()).toInt()), Dimension.Pixels(h.coerceAtMost(Int.MAX_VALUE.toLong()).toInt()))
    }
}
