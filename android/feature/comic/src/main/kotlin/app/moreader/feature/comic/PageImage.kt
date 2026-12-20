package app.moreader.feature.comic

import android.content.Context
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import coil3.ImageLoader
import coil3.compose.SubcomposeAsyncImage
import coil3.request.ImageRequest
import coil3.size.Dimension
import coil3.size.Size

/**
 * The request for a page at [widthPx] (0: the original). The size is set explicitly, with the
 * width only, so the displayed and the preloaded request have the same memory-cache key whatever
 * the layout constraints are (a scrolling page has unbounded ones).
 */
internal fun pageRequest(context: Context, model: Any, widthPx: Int): ImageRequest =
    ImageRequest.Builder(context)
        .data(model)
        .size(if (widthPx > 0) Size(Dimension.Pixels(widthPx), Dimension.Undefined) else Size.ORIGINAL)
        .build()

/** One image with a spinner while it loads and a retry button when it fails. */
@Composable
internal fun PageImage(
    model: Any,
    widthPx: Int,
    imageLoader: ImageLoader,
    palette: ComicPalette,
    contentScale: ContentScale,
    modifier: Modifier = Modifier,
    alignment: Alignment = Alignment.Center,
    onLoaded: ((width: Int, height: Int) -> Unit)? = null,
) {
    val context = LocalContext.current
    var attempt by remember(model, widthPx) { mutableIntStateOf(0) }
    key(attempt) {
        val request = remember(model, widthPx) { pageRequest(context, model, widthPx) }
        SubcomposeAsyncImage(
            model = request,
            contentDescription = null,
            imageLoader = imageLoader,
            modifier = modifier,
            alignment = alignment,
            contentScale = contentScale,
            onSuccess = { state ->
                val image = state.result.image
                if (onLoaded != null && image.width > 0 && image.height > 0) {
                    onLoaded(image.width, image.height)
                }
            },
            loading = {
                Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    CircularProgressIndicator(color = palette.accent, strokeWidth = 2.dp)
                }
            },
            error = {
                Column(
                    Modifier.fillMaxSize().padding(8.dp),
                    verticalArrangement = Arrangement.Center,
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    Text(
                        stringResource(R.string.comic_page_failed),
                        color = palette.onBackground,
                        textAlign = TextAlign.Center,
                    )
                    OutlinedButton(onClick = { attempt += 1 }) { Text(stringResource(R.string.comic_retry)) }
                }
            },
        )
    }
}
