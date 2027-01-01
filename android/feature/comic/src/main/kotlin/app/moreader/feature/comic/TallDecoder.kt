package app.moreader.feature.comic

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.BitmapRegionDecoder
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Rect
import android.media.ExifInterface
import app.moreader.marks.mark
import coil3.Image
import coil3.ImageLoader
import coil3.decode.DecodeResult
import coil3.decode.Decoder
import coil3.fetch.SourceFetchResult
import coil3.request.Options
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive

/**
 * A tall page as strips drawn one below the other. They are immutable bitmaps, which Android hands to the GPU only when
 * they are drawn, so only the strips on screen are uploaded, and no single one is too large to draw.
 */
internal class StripImage(
    val strips: List<Bitmap>,
    override val width: Int,
    override val height: Int,
) : Image {
    override val size: Long = strips.sumOf { it.allocationByteCount.toLong() }
    override val shareable: Boolean = true

    // No anti-aliasing: two strips that meet must not leave a line between them.
    private val paint = Paint(Paint.FILTER_BITMAP_FLAG)

    override fun draw(canvas: Canvas) {
        var top = 0f
        for (strip in strips) {
            canvas.drawBitmap(strip, 0f, top, paint)
            top += strip.height
        }
    }
}

/**
 * Decodes a tall page region by region at the width it is shown, at most [limitBytes] in all ([tallTarget]). Each region
 * reads the rows above it again (the price Mihon notes), but only one strip is ever in the making beside those done.
 * Anything it cannot do (a format the region decoder does not read, no memory left) it leaves to the usual decoder, which
 * scales the page down to the budget of any page.
 */
internal class TallDecoder(
    private val source: SourceFetchResult,
    private val target: Pair<Int, Int>,
) : Decoder {
    override suspend fun decode(): DecodeResult? {
        val made = ArrayList<Bitmap>()
        return try {
            val (width, height) = target
            val path = source.source.file().toFile().path
            // A turned picture is the usual decoder's work.
            if (ExifInterface(path).getAttributeInt(ExifInterface.TAG_ORIENTATION, 1) > 1) return null
            @Suppress("DEPRECATION")
            val regions = BitmapRegionDecoder.newInstance(path, false)
            try {
                var sample = 1
                while (regions.width / (sample * 2) >= width) sample *= 2
                val options = BitmapFactory.Options().apply { inSampleSize = sample }
                for (strip in strips(width, height)) {
                    currentCoroutineContext().ensureActive()
                    val from = (strip.top.toLong() * regions.height / height).toInt()
                    val to = (strip.bottom.toLong() * regions.height / height).toInt().coerceAtLeast(from + 1)
                    val region = regions.decodeRegion(Rect(0, from, regions.width, to), options) ?: return null
                    val scaled = Bitmap.createScaledBitmap(region, width, strip.bottom - strip.top, true)
                    if (scaled !== region) region.recycle()
                    made += if (scaled.isMutable) scaled.copy(Bitmap.Config.ARGB_8888, false).also { scaled.recycle() } else scaled
                }
            } finally {
                regions.recycle()
            }
            mark { "comic.strips count=${made.size} ${width}x$height" }
            DecodeResult(StripImage(made, width, height), isSampled = true)
        } catch (e: kotlinx.coroutines.CancellationException) {
            made.forEach(Bitmap::recycle)
            throw e
        } catch (_: Exception) {
            made.forEach(Bitmap::recycle)
            null
        } catch (_: OutOfMemoryError) {
            made.forEach(Bitmap::recycle)
            null
        }
    }

    class Factory(
        private val shownPx: Int,
        private val limitBytes: Long,
    ) : Decoder.Factory {
        override fun create(
            result: SourceFetchResult,
            options: Options,
            imageLoader: ImageLoader,
        ): Decoder? {
            val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
            BitmapFactory.decodeStream(result.source.source().peek().inputStream(), null, bounds)
            val target = tallTarget(bounds.outWidth, bounds.outHeight, shownPx, limitBytes) ?: return null
            return TallDecoder(result, target)
        }
    }
}
