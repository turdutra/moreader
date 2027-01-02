package app.moreader.feature.comic

/** One page of a comic, as `GET /api/v1/items/{id}/pages` lists it (ADR 0012). */
data class PageInfo(
    /** The server's page index, what the image URL takes. */
    val index: Int,
    val name: String,
    /** Pixel size; null when the server did not decode the image to find out. */
    val width: Int? = null,
    val height: Int? = null,
    /** A person hid it: the reader skips it (ADR 0039 slice 13). */
    val hidden: Boolean = false,
) {
    /** True for a page known to be wider than tall (a double-page spread drawn as one image). */
    val isLandscape: Boolean
        get() = width != null && height != null && width > height

    /** Width over height, if both are known and positive (see [shapeOf]). */
    val aspectRatio: Float?
        get() = if (width != null && height != null) shapeOf(width, height) else null
}

/** No page is more than this many times as long as it is wide, or the other way round, as far as the layout goes. */
private const val MAX_SHAPE = 100f

/**
 * Width over height of an image, null when it has none. Kept within reason: an image one pixel wide and thousands high,
 * drawn as wide as the screen, would be longer than Compose can lay out, and that ends the app.
 */
internal fun shapeOf(width: Int, height: Int): Float? =
    if (width > 0 && height > 0) (width.toFloat() / height).coerceIn(1 / MAX_SHAPE, MAX_SHAPE) else null

/**
 * Where the reader gets its pages from. The module has no networking: the app implements this over
 * its API client and supplies a Coil `ImageLoader` that adds the auth headers.
 */
interface PageSource {
    /** The pages in reading order. Throws when the list cannot be loaded; the reader offers a retry. */
    suspend fun pages(): List<PageInfo>

    /**
     * When [pages] answered from what was known before: the pages as they really are, once that is known. Null when there
     * is nothing to add, also when it could not be found out. Never throws.
     */
    suspend fun confirmed(): List<PageInfo>? = null

    /**
     * The Coil model (a URL string, `Uri` or any data the app's `ImageLoader` understands) for the
     * page with server index [index], at most [maxWidthPx] pixels wide. [maxWidthPx] `<= 0` asks for
     * the original image (fit "original"). The same arguments must give an equal model, so that
     * preloaded pages hit Coil's memory and disk caches.
     */
    fun imageRequest(index: Int, maxWidthPx: Int): Any
}
