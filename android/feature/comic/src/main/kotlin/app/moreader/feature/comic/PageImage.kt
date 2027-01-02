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
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import app.moreader.marks.mark
import app.moreader.marks.markDrawn
import coil3.ImageLoader
import coil3.annotation.ExperimentalCoilApi
import coil3.decode.BlackholeDecoder
import coil3.request.CachePolicy
import coil3.compose.SubcomposeAsyncImage
import coil3.compose.SubcomposeAsyncImageContent
import coil3.request.ImageRequest
import coil3.size.Precision
import coil3.size.Scale

/**
 * The request for a page at [widthPx] (0: the original). The size is set explicitly, from the width, the
 * server-measured shape of [page] and the memory budget ([PageDecode]), so the displayed and the preloaded
 * request have the same memory-cache key whatever the layout constraints are (a scrolling page has unbounded
 * ones), and a tall page is decoded scaled down instead of at a size that cannot be drawn. [Precision.INEXACT]:
 * a page is never enlarged beyond its own pixels.
 */
internal fun pageRequest(
    context: Context,
    model: Any,
    widthPx: Int,
    page: PageInfo? = null,
    budgetBytes: Long = PageDecode.BUDGET_BYTES,
    /** Above 0, a tall page is decoded in strips of at most this many bytes in all ([TallDecoder]). */
    tallLimit: Long = 0,
): ImageRequest =
    ImageRequest.Builder(context)
        .data(model)
        .size(PageDecode.size(widthPx, page, budgetBytes))
        .precision(Precision.INEXACT)
        // Fit inside the box whatever the content scale of the view (a cropped thumbnail asks for FILL).
        .scale(Scale.FIT)
        .apply { if (tallLimit > 0 && mayBeTall(page)) decoderFactory(TallDecoder.Factory(widthPx, tallLimit)) }
        .build()

/** Brings the image to the disk without decoding it. */
@OptIn(ExperimentalCoilApi::class)
internal fun ImageRequest.fetchOnly(): ImageRequest =
    newBuilder().decoderFactory(BlackholeDecoder.Factory()).memoryCachePolicy(CachePolicy.DISABLED).build()

/** Tall, or of a shape nobody knows yet: the decoder reads the size and decides. */
internal fun mayBeTall(page: PageInfo?): Boolean = page?.aspectRatio?.let { it <= 1f / 3 } ?: true

/**
 * One image with a spinner while it loads and a retry button when it fails. It is not asked for before [mayLoad]; once it
 * was, that no longer matters.
 */
@Composable
internal fun PageImage(
    model: Any,
    widthPx: Int,
    page: PageInfo?,
    imageLoader: ImageLoader,
    palette: ComicPalette,
    contentScale: ContentScale,
    modifier: Modifier = Modifier,
    alignment: Alignment = Alignment.Center,
    onLoaded: ((width: Int, height: Int) -> Unit)? = null,
    /** The image is there ([shown]) or cannot be had: nothing is on its way any more. */
    onArrived: (shown: Boolean) -> Unit = {},
    mayLoad: Boolean = true,
    tallLimit: Long = 0,
) {
    var started by remember(model) { mutableStateOf(false) }
    if (mayLoad) started = true
    if (!started) {
        Spinner(palette, modifier)
        return
    }
    val context = LocalContext.current
    var attempt by remember(model, widthPx) { mutableIntStateOf(0) }
    key(attempt) {
        val request = remember(model, widthPx) { pageRequest(context, model, widthPx, page, tallLimit = tallLimit) }
        SubcomposeAsyncImage(
            model = request,
            contentDescription = null,
            imageLoader = imageLoader,
            modifier = modifier,
            contentScale = contentScale,
            // Only here: given to the whole, it places the picture's box as well, and a part of a page would move twice.
            success = { SubcomposeAsyncImageContent(alignment = alignment) },
            onSuccess = { state ->
                val image = state.result.image
                mark { "comic.image page=${page?.index?.plus(1)} width=$widthPx from=${state.result.dataSource} ${image.width}x${image.height}" }
                markDrawn { "comic.drawn page=${page?.index?.plus(1)} width=$widthPx" }
                if (onLoaded != null && image.width > 0 && image.height > 0) {
                    onLoaded(image.width, image.height)
                }
                onArrived(true)
            },
            onError = { onArrived(false) },
            loading = { Spinner(palette, Modifier.fillMaxSize()) },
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

@Composable
private fun Spinner(palette: ComicPalette, modifier: Modifier) {
    Box(modifier, contentAlignment = Alignment.Center) {
        CircularProgressIndicator(color = palette.accent, strokeWidth = 2.dp)
    }
}
