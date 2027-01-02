package app.moreader.feature.comic

/** What the reader is shown in: the whole window, in dp. */
data class ComicWindow(val widthDp: Float, val heightDp: Float, val density: Float)

/**
 * What the reader asks [source] for when a comic of [pages] pages opens at [startPage] (1-based) in [window]: the pages on
 * screen and those after them, [count] in all. For whoever wants them on the phone before it opens; the shapes of the pages
 * are not known then, as they are not when the reader opens from a number of pages alone.
 */
fun firstImages(
    source: PageSource,
    settings: ComicSettings,
    pages: Int,
    startPage: Int,
    window: ComicWindow,
    count: Int,
    /** The pages' shapes, when the list is known already: widths and halves are then as the reader will have them. */
    infos: List<PageInfo>? = null,
): List<Any> {
    if (pages <= 0) return emptyList()
    val mode = effectiveMode(settings, window.widthDp, window.heightDp)
    val split = settings.splitWide && mode == ReaderMode.SINGLE
    val spreads =
        buildSpreads(
            pages,
            mode == ReaderMode.DOUBLE,
            settings.coverAlone,
            isWide = { infos?.getOrNull(it)?.isLandscape == true },
            split = { split && isWide(infos?.getOrNull(it)?.aspectRatio) },
        )
    val first = spreads[spreadIndexOf(spreads, startPage - 1)].first()
    return (first until minOf(pages, first + count)).map { page ->
        val width =
            if (mode == ReaderMode.WEBTOON) {
                requestWidthPx(PageFit.WIDTH, window.widthDp, window.heightDp, window.density, 1, null, WEBTOON_MAX_WIDTH_DP)
            } else {
                val across = spreads[spreadIndexOf(spreads, page)].size
                val aspect = infos?.getOrNull(page)?.aspectRatio
                requestWidthPx(
                    settings.fit,
                    window.widthDp,
                    window.heightDp,
                    window.density,
                    across,
                    aspect,
                    halves = if (split && isWide(aspect)) 2 else 1,
                )
            }
        source.imageRequest(page, width)
    }
}
