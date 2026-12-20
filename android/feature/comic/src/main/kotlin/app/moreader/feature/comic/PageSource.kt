package app.moreader.feature.comic

/** One page of a comic, as `GET /api/v1/items/{id}/pages` lists it (ADR 0012). */
data class PageInfo(
    /** The server's page index, what the image URL takes. */
    val index: Int,
    val name: String,
    /** Pixel size; null when the server did not decode the image to find out. */
    val width: Int? = null,
    val height: Int? = null,
) {
    /** True for a page known to be wider than tall (a double-page spread drawn as one image). */
    val isLandscape: Boolean
        get() = width != null && height != null && width > height

    /** Width over height, if both are known and positive. */
    val aspectRatio: Float?
        get() = if (width != null && height != null && width > 0 && height > 0) width.toFloat() / height else null
}

/**
 * Where the reader gets its pages from. The module has no networking: the app implements this over
 * its API client and supplies a Coil `ImageLoader` that adds the auth headers.
 */
interface PageSource {
    /** The pages in reading order. Throws when the list cannot be loaded; the reader offers a retry. */
    suspend fun pages(): List<PageInfo>

    /**
     * The Coil model (a URL string, `Uri` or any data the app's `ImageLoader` understands) for the
     * page with server index [index], at most [maxWidthPx] pixels wide. [maxWidthPx] `<= 0` asks for
     * the original image (fit "original"). The same arguments must give an equal model, so that
     * preloaded pages hit Coil's memory and disk caches.
     */
    fun imageRequest(index: Int, maxWidthPx: Int): Any
}
