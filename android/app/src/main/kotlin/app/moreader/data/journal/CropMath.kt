package app.moreader.data.journal

import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

/*
 * The arithmetic of page regions: a region is kept as fractions of the page (ADR 0023), drawn as pixels of whatever
 * size the page image has, and chosen with a frame dragged over the page fitted into the screen. No Android types.
 */

data class PixelRect(
    val x: Int,
    val y: Int,
    val width: Int,
    val height: Int,
)

/** [rect] in the pixels of an image of [width] by [height]: inside the image and at least one pixel. */
fun cropPixels(
    rect: PageRect,
    width: Int,
    height: Int,
): PixelRect {
    val x = (rect.x * width).roundToInt().coerceIn(0, width - 1)
    val y = (rect.y * height).roundToInt().coerceIn(0, height - 1)
    val right = ((rect.x + rect.w) * width).roundToInt().coerceIn(x + 1, width)
    val bottom = ((rect.y + rect.h) * height).roundToInt().coerceIn(y + 1, height)
    return PixelRect(x, y, right - x, bottom - y)
}

/** Where an image of [imageWidth] by [imageHeight] sits when fitted, centred, into a container (all in pixels). */
data class Bounds(
    val left: Float,
    val top: Float,
    val width: Float,
    val height: Float,
)

fun fittedBounds(
    containerWidth: Float,
    containerHeight: Float,
    imageWidth: Float,
    imageHeight: Float,
): Bounds {
    if (containerWidth <= 0 || containerHeight <= 0 || imageWidth <= 0 || imageHeight <= 0) return Bounds(0f, 0f, 0f, 0f)
    val scale = min(containerWidth / imageWidth, containerHeight / imageHeight)
    val w = imageWidth * scale
    val h = imageHeight * scale
    return Bounds((containerWidth - w) / 2, (containerHeight - h) / 2, w, h)
}

/** The part of the frame a drag takes hold of. */
enum class CropHandle { TopLeft, TopRight, BottomLeft, BottomRight, Move }

/** No side of a region gets smaller than this fraction of the page. */
const val MIN_REGION = 0.05

/** The frame after dragging [handle] by ([dx], [dy]) fractions of the page; it stays on the page. */
fun drag(
    rect: PageRect,
    handle: CropHandle,
    dx: Double,
    dy: Double,
): PageRect {
    if (handle == CropHandle.Move) {
        return rect.copy(x = (rect.x + dx).coerceIn(0.0, max(0.0, 1.0 - rect.w)), y = (rect.y + dy).coerceIn(0.0, max(0.0, 1.0 - rect.h)))
    }
    var left = rect.x
    var top = rect.y
    var right = rect.x + rect.w
    var bottom = rect.y + rect.h
    if (handle == CropHandle.TopLeft || handle == CropHandle.BottomLeft) {
        left = (left + dx).coerceIn(0.0, right - MIN_REGION)
    } else {
        right = (right + dx).coerceIn(left + MIN_REGION, 1.0)
    }
    if (handle == CropHandle.TopLeft || handle == CropHandle.TopRight) {
        top = (top + dy).coerceIn(0.0, bottom - MIN_REGION)
    } else {
        bottom = (bottom + dy).coerceIn(top + MIN_REGION, 1.0)
    }
    return PageRect(left, top, right - left, bottom - top)
}

/** Which handle a finger at ([x], [y]) fractions of the page takes: a corner within ([reachX], [reachY]), else the frame. */
fun handleAt(
    rect: PageRect,
    x: Double,
    y: Double,
    reachX: Double,
    reachY: Double,
): CropHandle {
    val corners =
        listOf(
            CropHandle.TopLeft to (rect.x to rect.y),
            CropHandle.TopRight to (rect.x + rect.w to rect.y),
            CropHandle.BottomLeft to (rect.x to rect.y + rect.h),
            CropHandle.BottomRight to (rect.x + rect.w to rect.y + rect.h),
        )
    return corners
        .filter { (_, p) -> kotlin.math.abs(p.first - x) <= reachX && kotlin.math.abs(p.second - y) <= reachY }
        .minByOrNull { (_, p) -> (p.first - x) * (p.first - x) + (p.second - y) * (p.second - y) }
        ?.first ?: CropHandle.Move
}
