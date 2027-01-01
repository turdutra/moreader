package app.moreader.feature.comic

import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min

// What of a page is shown (ADR 0039 slice 8): borders cut off and wide pages split. Pure, and the twin of
// web/src/lib/reader/pageView.ts; both are checked against fixtures/comic-view.json. Places on a page (bookmarks,
// clippings, outlines) are always those of the whole page: [toShown] and [toWhole] convert.

/** A rectangle on a page, as fractions of the whole page. */
internal data class PageBox(val x: Float, val y: Float, val w: Float, val h: Float) {
    val isWhole: Boolean get() = x <= 0f && y <= 0f && w >= 1f && h >= 1f

    companion object {
        val WHOLE = PageBox(0f, 0f, 1f, 1f)
    }
}

/** A side is never cut by more than this share of the page. */
private const val MAX_CUT = 0.25f

/** With less of the page than this left between the borders it is a blank or a title page: it stays whole. */
private const val MIN_CONTENT = 0.2f

/** How far a channel may be from the border's colour: scan noise and JPEG artefacts. */
private const val TOLERANCE = 40

/** This share of a line may differ and the line is still border. */
private const val SPECKS = 0.01f

/**
 * What is left of a page once its borders of one even colour (white, black, paper) are taken off. [pixels] are the ARGB
 * pixels, row by row, of a small copy of the whole page. Each side is looked at by itself.
 */
internal fun findContent(pixels: IntArray, width: Int, height: Int): PageBox {
    if (width < 8 || height < 8 || pixels.size < width * height) return PageBox.WHOLE
    val top = borderLines(height, width) { line, i -> pixels[line * width + i] }
    val bottom = borderLines(height, width) { line, i -> pixels[(height - 1 - line) * width + i] }
    val rows = height - top - bottom
    if (rows <= 0) return PageBox.WHOLE
    val left = borderLines(width, rows) { line, i -> pixels[(top + i) * width + line] }
    val right = borderLines(width, rows) { line, i -> pixels[(top + i) * width + width - 1 - line] }
    val columns = width - left - right
    if (columns <= 0 || columns.toFloat() * rows < MIN_CONTENT * width * height) return PageBox.WHOLE
    val l = min(left, (width * MAX_CUT).toInt())
    val r = min(right, (width * MAX_CUT).toInt())
    val t = min(top, (height * MAX_CUT).toInt())
    val b = min(bottom, (height * MAX_CUT).toInt())
    return PageBox(l.toFloat() / width, t.toFloat() / height, (width - l - r).toFloat() / width, (height - t - b).toFloat() / height)
}

/** How many of the [lines], counted from one edge, are border. */
private inline fun borderLines(lines: Int, length: Int, pixel: (line: Int, i: Int) -> Int): Int {
    val channels = Array(3) { IntArray(256) }
    for (i in 0 until length) {
        val p = pixel(0, i)
        channels[0][(p shr 16) and 255]++
        channels[1][(p shr 8) and 255]++
        channels[2][p and 255]++
    }
    val (r, g, b) = channels.map { median(it, length) }
    // Only white, black and paper are borders: a page that fades into blue is art.
    val luma = (r * 299 + g * 587 + b * 114) / 1000
    if ((luma in 65..149) || max(r, max(g, b)) - min(r, min(g, b)) > 80) return 0
    val allowed = (length * SPECKS).toInt()
    var line = 0
    while (line < lines) {
        var other = 0
        for (i in 0 until length) {
            val p = pixel(line, i)
            val off = max(abs(((p shr 16) and 255) - r), max(abs(((p shr 8) and 255) - g), abs((p and 255) - b)))
            if (off > TOLERANCE && ++other > allowed) return line
        }
        line++
    }
    return line
}

private fun median(counts: IntArray, total: Int): Int {
    var seen = 0
    for (value in counts.indices) {
        seen += counts[value]
        if (seen * 2 >= total) return value
    }
    return 255
}

/** A page this many times as wide as high is two pages in one. */
private const val WIDE = 1.2f

/** Whether a page of this shape (width over height) is split in two. */
internal fun isWide(aspect: Float?): Boolean = aspect != null && aspect >= WIDE - 1e-4f

/** The half of [box] that is read first ([second] false) or second: right to left reads the right half first. */
internal fun halfBox(box: PageBox, second: Boolean, rtl: Boolean): PageBox {
    val half = box.w / 2
    return PageBox(if (second != rtl) box.x + half else box.x, box.y, half, box.h)
}

/** Where a rectangle of the whole page is on the part [view] that is shown; null when none of it is there. */
internal fun toShown(rect: PageBox, view: PageBox): PageBox? {
    val x0 = max(rect.x, view.x)
    val y0 = max(rect.y, view.y)
    val x1 = min(rect.x + rect.w, view.x + view.w)
    val y1 = min(rect.y + rect.h, view.y + view.h)
    if (x1 <= x0 || y1 <= y0) return null
    return PageBox((x0 - view.x) / view.w, (y0 - view.y) / view.h, (x1 - x0) / view.w, (y1 - y0) / view.h)
}

/** The other way: a rectangle on the part [view] as one of the whole page. */
internal fun toWhole(rect: PageBox, view: PageBox): PageBox =
    PageBox(view.x + rect.x * view.w, view.y + rect.y * view.h, rect.w * view.w, rect.h * view.h)

/** Whether the middle of [rect] (of the whole page) is in the half of [content] that is read second. */
internal fun isInSecondHalf(rect: PageBox, content: PageBox, rtl: Boolean): Boolean =
    (rect.x + rect.w / 2 > content.x + content.w / 2) != rtl
