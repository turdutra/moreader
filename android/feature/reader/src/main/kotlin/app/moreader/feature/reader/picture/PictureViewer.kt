package app.moreader.feature.reader.picture

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectTransformGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import app.moreader.feature.reader.R
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

object PictureTags {
    const val VIEWER = "reader-picture"
    const val CLOSE = "reader-picture-close"
    const val IMAGE = "reader-picture-image"
    const val FAILED = "reader-picture-failed"
}

/** The largest decoded picture, as for comic pages (`PageDecode`): 32 MB, 8 megapixels. */
internal const val PICTURE_BUDGET_BYTES = 32L * 1024 * 1024

/** The power of two a picture of [width] x [height] is scaled down by so that it fits the budget. */
internal fun sampleSize(
    width: Int,
    height: Int,
    budgetBytes: Long = PICTURE_BUDGET_BYTES,
): Int {
    var sample = 1
    while ((width.toLong() / sample) * (height.toLong() / sample) * 4 > budgetBytes) sample *= 2
    return sample
}

/** [bytes] as a picture that fits the budget; null when they are none this phone can show. */
internal fun decodeBounded(bytes: ByteArray): Bitmap? {
    val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
    if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return null
    return try {
        BitmapFactory.decodeByteArray(
            bytes,
            0,
            bytes.size,
            BitmapFactory.Options().apply { inSampleSize = sampleSize(bounds.outWidth, bounds.outHeight) },
        )
    } catch (_: OutOfMemoryError) {
        null
    }
}

private class Decoded(
    val bitmap: Bitmap?,
)

private const val MAX_ZOOM = 8f

/**
 * A picture large over the page, with zoom and pan. Back closes it. The page underneath is not touched: the place does
 * not move. Its words are shown and read by TalkBack.
 */
@Composable
internal fun PictureViewer(
    picture: TappedPicture,
    onClose: () -> Unit,
) {
    val decoded by produceState<Decoded?>(null, picture) {
        value = Decoded(withContext(Dispatchers.Default) { picture.load()?.let(::decodeBounded) })
    }
    var zoom by remember(picture) { mutableFloatStateOf(1f) }
    var pan by remember(picture) { mutableStateOf(Offset.Zero) }
    var size by remember { mutableStateOf(IntSize.Zero) }
    BackHandler(onBack = onClose)

    fun move(
        scale: Float,
        by: Offset,
    ) {
        zoom = scale.coerceIn(1f, MAX_ZOOM)
        val reachX = size.width * (zoom - 1) / 2
        val reachY = size.height * (zoom - 1) / 2
        pan = Offset((pan.x + by.x).coerceIn(-reachX, reachX), (pan.y + by.y).coerceIn(-reachY, reachY))
    }
    Box(
        Modifier
            .fillMaxSize()
            .background(Color.Black)
            .testTag(PictureTags.VIEWER)
            .pointerInput(picture) { detectTransformGestures { _, by, scale, _ -> move(zoom * scale, by) } }
            // Also swallows taps: the page underneath does not turn.
            .pointerInput(picture) { detectTapGestures(onDoubleTap = { move(if (zoom > 1f) 1f else 3f, Offset.Zero) }) },
    ) {
        val words = picture.alt?.takeIf { it.isNotBlank() }
        val spoken = words ?: stringResource(R.string.reader_picture)
        val now = decoded
        val bitmap = now?.bitmap
        if (bitmap != null) {
            Image(
                bitmap.asImageBitmap(),
                contentDescription = spoken,
                contentScale = ContentScale.Fit,
                modifier =
                    Modifier
                        .fillMaxSize()
                        .testTag(PictureTags.IMAGE)
                        .onSizeChanged { size = it }
                        .graphicsLayer {
                            scaleX = zoom
                            scaleY = zoom
                            translationX = pan.x
                            translationY = pan.y
                        },
            )
        } else if (now == null) {
            CircularProgressIndicator(Modifier.align(Alignment.Center))
        } else {
            Text(
                stringResource(R.string.reader_picture_failed),
                Modifier.align(Alignment.Center).padding(24.dp).testTag(PictureTags.FAILED),
                color = Color.White,
            )
        }
        IconButton(
            onClick = onClose,
            modifier = Modifier.align(Alignment.TopEnd).windowInsetsPadding(WindowInsets.safeDrawing).testTag(PictureTags.CLOSE),
        ) {
            Icon(Icons.Filled.Close, contentDescription = stringResource(R.string.reader_picture_close), tint = Color.White)
        }
        if (words != null) {
            Text(
                words,
                Modifier
                    .align(Alignment.BottomCenter)
                    .fillMaxWidth()
                    .background(Color.Black.copy(alpha = 0.7f))
                    .windowInsetsPadding(WindowInsets.safeDrawing)
                    .padding(16.dp),
                color = Color.White,
            )
        }
    }
}
