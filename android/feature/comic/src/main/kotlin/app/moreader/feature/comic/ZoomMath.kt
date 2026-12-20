package app.moreader.feature.comic

import kotlin.math.max

internal const val ZOOM_MAX = 4f
internal const val DOUBLE_TAP_ZOOM = 2.5f

/**
 * A zoom as a `graphicsLayer` applies it: scale about the centre of the view, then translate.
 * [offsetX] and [offsetY] are in pixels.
 */
internal data class Zoom(
    val scale: Float = 1f,
    val offsetX: Float = 0f,
    val offsetY: Float = 0f,
) {
    /** True once zoomed in enough to count (the pager then stops swiping). */
    val zoomed: Boolean get() = scale > 1.01f
}

/**
 * Applies a pinch/pan step. [cx] and [cy] are the gesture centre relative to the view centre;
 * the content point under it stays under it. The result keeps the picture covering the view.
 */
internal fun zoomBy(
    zoom: Zoom,
    factor: Float,
    cx: Float,
    cy: Float,
    panX: Float,
    panY: Float,
    width: Float,
    height: Float,
): Zoom {
    val newScale = (zoom.scale * factor).coerceIn(1f, ZOOM_MAX)
    if (newScale <= 1f) return Zoom()
    val ratio = newScale / zoom.scale
    val x = cx - (cx - zoom.offsetX) * ratio + panX
    val y = cy - (cy - zoom.offsetY) * ratio + panY
    val maxX = max(0f, width * (newScale - 1f) / 2f)
    val maxY = max(0f, height * (newScale - 1f) / 2f)
    return Zoom(newScale, x.coerceIn(-maxX, maxX), y.coerceIn(-maxY, maxY))
}

/** Double-tap: back to 1x when zoomed, else [DOUBLE_TAP_ZOOM] around the tap. */
internal fun doubleTapZoom(zoom: Zoom, tapX: Float, tapY: Float, width: Float, height: Float): Zoom =
    if (zoom.zoomed) Zoom() else zoomBy(zoom, DOUBLE_TAP_ZOOM, tapX, tapY, 0f, 0f, width, height)
