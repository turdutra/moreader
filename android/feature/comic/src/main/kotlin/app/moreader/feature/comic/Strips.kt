package app.moreader.feature.comic

import kotlin.math.roundToInt
import kotlin.math.sqrt

// Tall pages (webtoon strips): decoded once at the width shown, in strips of a few MB (ADR 0039 slice 8). The maths.

/** A page at least this many times as high as wide is a tall one. */
private const val TALL = 3

private const val BYTES_PER_PIXEL = 4L

/** One strip: what one texture upload may be. */
internal const val STRIP_BYTES = 8L * 1024 * 1024

/**
 * The most a tall page, all its strips together, may take, by the heap class of the device (`memoryClass`, in MB): half of
 * it, at most 192 MB, and on a device that is low on RAM no more than any other page.
 */
internal fun tallLimitBytes(memoryClassMb: Int, lowRam: Boolean): Long =
    if (lowRam) {
        PageDecode.BUDGET_BYTES
    } else {
        (memoryClassMb * 1024L * 1024 / 2).coerceIn(PageDecode.BUDGET_BYTES, 192L * 1024 * 1024)
    }

/**
 * The size to decode a tall page of [width]x[height] at, shown [shownPx] wide (0: as it is): the width shown, never more
 * than the page has, scaled down when all of it would be more than [limitBytes]. Null for a page that is not tall, or that
 * fits the budget of any page as it is: those are decoded like every other.
 */
internal fun tallTarget(width: Int, height: Int, shownPx: Int, limitBytes: Long): Pair<Int, Int>? {
    if (width <= 0 || height <= 0 || height < width.toLong() * TALL) return null
    val w = if (shownPx > 0) minOf(shownPx, width) else width
    val h = (height.toDouble() * w / width).roundToInt().coerceAtLeast(1)
    val bytes = BYTES_PER_PIXEL * w * h
    if (bytes <= PageDecode.BUDGET_BYTES) return null
    if (bytes <= limitBytes) return w to h
    val k = sqrt(limitBytes.toDouble() / bytes)
    return (w * k).toInt().coerceAtLeast(1) to (h * k).toInt().coerceAtLeast(1)
}

/** What one region decoded at a time may take: a block of strips. */
internal const val BLOCK_BYTES = 32L * 1024 * 1024

/** One strip: rows [top] until [bottom] of the decoded page. */
internal data class Strip(val top: Int, val bottom: Int)

/** The strips of a decoded page of [width]x[height]: together all of it, each at most [STRIP_BYTES]. */
internal fun strips(width: Int, height: Int): List<Strip> {
    val rows = (STRIP_BYTES / (BYTES_PER_PIXEL * width.coerceAtLeast(1))).toInt().coerceAtLeast(1)
    return (0 until height step rows).map { Strip(it, minOf(height, it + rows)) }
}

/**
 * The strips of a page of [width]x[height] in the blocks they are decoded in, one region each: as many whole strips as the
 * region takes within [BLOCK_BYTES] (at least one). A region is [decodedWidth] wide: wider than [width] when the page is
 * scaled down from it (a sample size halves, no finer), and then a block has fewer strips.
 */
internal fun blocks(width: Int, height: Int, decodedWidth: Int = width): List<List<Strip>> {
    val strips = strips(width, height)
    val first = strips.firstOrNull() ?: return emptyList()
    val scale = decodedWidth.coerceAtLeast(width).toDouble() / width.coerceAtLeast(1)
    val stripBytes = BYTES_PER_PIXEL * width * (first.bottom - first.top) * scale * scale
    return strips.chunked((BLOCK_BYTES / stripBytes).toInt().coerceAtLeast(1))
}
