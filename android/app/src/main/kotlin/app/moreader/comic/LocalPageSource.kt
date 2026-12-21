package app.moreader.comic

import app.moreader.data.api.PageInfoDto
import app.moreader.data.download.DownloadLayout
import app.moreader.feature.comic.PageInfo
import app.moreader.feature.comic.PageSource
import java.io.File

/**
 * The comic reader's pages from a downloaded comic (ADR 0015): the page images the server rendered at the chosen width
 * were stored one file per page, so the reader needs no server. The page model is the [File] (Coil reads it; equal
 * arguments give an equal model). The width the reader asks for is ignored: the files have the width they were
 * downloaded at, and Coil still decodes them to the size box the reader derives from its budget.
 */
class LocalPageSource(
    private val dir: File,
    private val pages: List<PageInfoDto>,
) : PageSource {
    override suspend fun pages(): List<PageInfo> = pages.map {
        PageInfo(index = it.index, name = it.name, width = it.width, height = it.height)
    }

    override fun imageRequest(
        index: Int,
        maxWidthPx: Int,
    ): Any = File(dir, DownloadLayout.pageName(index))
}
