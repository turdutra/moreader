package app.moreader

import android.content.Context
import coil3.annotation.ExperimentalCoilApi
import coil3.decode.BlackholeDecoder
import coil3.memory.MemoryCache
import coil3.network.DeDupeConcurrentRequestStrategy
import coil3.network.NetworkFetcher
import coil3.network.okhttp.OkHttpNetworkFetcherFactory
import coil3.request.CachePolicy
import coil3.request.ImageRequest
import okhttp3.Call

/**
 * The memory the two image loaders may hold decoded bitmaps in. Coil gives every loader its own cache of
 * 25% of the app's heap by default, so the cover loader and the comic page loader together could take half
 * of it. Here the budget is explicit: the pages get [PAGES_PERCENT], the covers [COVERS_PERCENT], together
 * [TOTAL_PERCENT] of the heap class (what is left is for the bitmap being decoded, Compose, Room and the player).
 * A single decoded page is capped on its own (`PageDecode` in `:feature:comic`).
 */
object ImageMemory {
    const val PAGES_PERCENT = 0.15
    const val COVERS_PERCENT = 0.10
    const val TOTAL_PERCENT = PAGES_PERCENT + COVERS_PERCENT

    fun pages(context: Context): MemoryCache = MemoryCache.Builder().maxSizePercent(context, PAGES_PERCENT).build()

    fun covers(context: Context): MemoryCache = MemoryCache.Builder().maxSizePercent(context, COVERS_PERCENT).build()
}

/** A request that brings an image to the disk cache and no further. */
@OptIn(ExperimentalCoilApi::class)
fun imageToDisk(
    context: Context,
    model: Any,
): ImageRequest =
    ImageRequest
        .Builder(context)
        .data(model)
        .decoderFactory(BlackholeDecoder.Factory())
        .memoryCachePolicy(CachePolicy.DISABLED)
        .build()

/**
 * Loads images with the app's client. The same image asked for twice at once is fetched once: a comic's next page is
 * fetched ahead and laid out beside the one on screen at the same moment, and Coil by itself would download it twice.
 */
@OptIn(ExperimentalCoilApi::class)
fun imagesFrom(client: () -> Call.Factory): NetworkFetcher.Factory =
    OkHttpNetworkFetcherFactory(
        callFactory = client,
        concurrentRequestStrategy = { DeDupeConcurrentRequestStrategy() },
    )
