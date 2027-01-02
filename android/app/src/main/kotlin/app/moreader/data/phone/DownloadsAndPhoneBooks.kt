package app.moreader.data.phone

import app.moreader.data.download.DownloadManifest
import app.moreader.data.download.LocalBookFile
import app.moreader.data.download.LocalDownloads
import java.io.File

/** What the readers and the player open from the device: the server's downloads and the books from the phone. */
class DownloadsAndPhoneBooks(
    private val downloads: LocalDownloads,
    private val phone: LocalDownloads,
) : LocalDownloads {
    private fun of(itemId: Long) = if (PhoneIds.isPhone(itemId)) phone else downloads

    override suspend fun bookFile(itemId: Long): LocalBookFile? = of(itemId).bookFile(itemId)

    override suspend fun manifest(itemId: Long): DownloadManifest? = of(itemId).manifest(itemId)

    override suspend fun directory(itemId: Long): File? = of(itemId).directory(itemId)

    override suspend fun refreshPages(itemId: Long): DownloadManifest? = of(itemId).refreshPages(itemId)
}
