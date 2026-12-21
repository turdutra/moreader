package app.moreader.feature.comic

import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculateCentroid
import androidx.compose.foundation.gestures.calculateCentroidSize
import androidx.compose.foundation.gestures.calculatePan
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.PointerInputScope
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChanged
import kotlin.math.abs

@Stable
internal class ZoomState {
    var value by mutableStateOf(Zoom())
    val zoomed: Boolean get() = value.zoomed

    fun reset() {
        value = Zoom()
    }
}

/** Draws the content scaled and shifted by [state]. Apply it to the content inside the viewport. */
internal fun Modifier.zoomLayer(state: ZoomState): Modifier =
    graphicsLayer {
        val z = state.value
        scaleX = z.scale
        scaleY = z.scale
        translationX = z.offsetX
        translationY = z.offsetY
    }

/**
 * The gestures of a page viewport: a tap (reported with its x and the viewport width), a double
 * tap (zoom in on the tap, or back out) and pinch / pan. Pinch always zooms; a one-finger drag
 * pans only while zoomed (and only when [singleFingerPan]), so at 1x swipes reach the pager or the
 * list. The pinch is read in the Initial pass so the scrollables inside do not take it first.
 */
@Composable
internal fun Modifier.zoomGestures(
    state: ZoomState,
    singleFingerPan: Boolean,
    onLongPress: ((x: Float, width: Float) -> Unit)? = null,
    onTap: (x: Float, width: Float) -> Unit,
): Modifier {
    val latestTap by rememberUpdatedState(onTap)
    val latestLongPress by rememberUpdatedState(onLongPress)
    return this
        .pointerInput(state) {
            detectTapGestures(
                onDoubleTap = { o ->
                    state.value =
                        doubleTapZoom(
                            state.value,
                            o.x - size.width / 2f,
                            o.y - size.height / 2f,
                            size.width.toFloat(),
                            size.height.toFloat(),
                        )
                },
                onLongPress = { o -> latestLongPress?.invoke(o.x, size.width.toFloat()) },
                onTap = { o -> latestTap(o.x, size.width.toFloat()) },
            )
        }
        .pointerInput(state, singleFingerPan) { detectZoom(state, singleFingerPan) }
}

private suspend fun PointerInputScope.detectZoom(state: ZoomState, singleFingerPan: Boolean) {
    awaitEachGesture {
        var zoomAcc = 1f
        var panAcc = Offset.Zero
        var pastSlop = false
        awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
        do {
            val event = awaitPointerEvent(PointerEventPass.Initial)
            if (event.changes.any { it.isConsumed }) break
            val zoomChange = event.calculateZoom()
            val panChange = event.calculatePan()
            val multi = event.changes.count { it.pressed } >= 2
            if (!pastSlop) {
                zoomAcc *= zoomChange
                panAcc += panChange
                val zoomMotion = abs(1 - zoomAcc) * event.calculateCentroidSize(useCurrent = false)
                if (zoomMotion > viewConfiguration.touchSlop || panAcc.getDistance() > viewConfiguration.touchSlop) {
                    pastSlop = true
                }
            }
            if (pastSlop && (multi || (singleFingerPan && state.zoomed))) {
                if (zoomChange != 1f || panChange != Offset.Zero) {
                    val centroid = event.calculateCentroid(useCurrent = false)
                    state.value =
                        zoomBy(
                            state.value,
                            zoomChange,
                            centroid.x - size.width / 2f,
                            centroid.y - size.height / 2f,
                            panChange.x,
                            panChange.y,
                            size.width.toFloat(),
                            size.height.toFloat(),
                        )
                    event.changes.forEach { if (it.positionChanged()) it.consume() }
                }
            }
        } while (event.changes.any { it.pressed })
    }
}
