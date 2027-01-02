package app.moreader.feature.comic

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.BitmapRegionDecoder
import android.graphics.Canvas
import android.graphics.Matrix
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
 * Decodes a tall page at the width it is shown, at most [limitBytes] in all ([tallTarget]). A region of a JPEG or WebP
 * reads all rows above it again, so the page is decoded in blocks of several strips ([blocks]), not strip by strip. The
 * strips are cut out of a block and the block is freed before the next one: beside the strips already made there is one
 * region (at most [BLOCK_BYTES]) and, when it is scaled, one strip being copied.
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
                val options =
                    BitmapFactory.Options().apply {
                        inSampleSize = sample
                        inPreferredConfig = Bitmap.Config.ARGB_8888
                    }
                for (block in blocks(width, height, regions.width / sample)) {
                    currentCoroutineContext().ensureActive()
                    val top = block.first().top
                    val rows = block.last().bottom - top
                    val from = (top.toLong() * regions.height / height).toInt()
                    val to = (block.last().bottom.toLong() * regions.height / height).toInt().coerceAtLeast(from + 1)
                    val region = regions.decodeRegion(Rect(0, from, regions.width, to), options) ?: return null
                    try {
                        for (strip in block) {
                            currentCoroutineContext().ensureActive()
                            made += cut(region, width, rows, strip.top - top, strip.bottom - strip.top)
                        }
                    } finally {
                        // A block of one strip that needed no scaling is that strip.
                        if (made.lastOrNull() !== region) region.recycle()
                    }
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

    /**
     * Rows [top] to [top] + [height] of a block that is [width] wide and [rows] high once at the page's size, cut out of
     * its decoded [region] as an immutable bitmap of its own.
     */
    private fun cut(region: Bitmap, width: Int, rows: Int, top: Int, height: Int): Bitmap {
        val strip =
            if (region.width == width && region.height == rows) {
                Bitmap.createBitmap(region, 0, top, width, height)
            } else {
                // Scaled straight from the region: a scaled copy of the whole block would be a block more.
                Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888).also {
                    val matrix = Matrix()
                    matrix.setScale(width.toFloat() / region.width, rows.toFloat() / region.height)
                    matrix.postTranslate(0f, -top.toFloat())
                    Canvas(it).drawBitmap(region, matrix, Paint(Paint.FILTER_BITMAP_FLAG))
                }
            }
        return if (strip.isMutable) strip.copy(Bitmap.Config.ARGB_8888, false).also { strip.recycle() } else strip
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
