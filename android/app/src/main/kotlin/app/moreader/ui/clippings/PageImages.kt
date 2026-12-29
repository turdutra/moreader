package app.moreader.ui.clippings

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Color
import android.graphics.pdf.PdfRenderer
import android.os.ParcelFileDescriptor
import app.moreader.data.api.MoreaderApi
import app.moreader.data.download.DownloadLayout
import app.moreader.data.download.LocalDownloads
import app.moreader.data.journal.PageRect
import app.moreader.data.journal.cropPixels
import app.moreader.data.model.ItemKind
import app.moreader.data.repo.BookRepository
import coil3.ImageLoader
import coil3.request.CachePolicy
import coil3.request.ImageRequest
import coil3.request.SuccessResult
import coil3.request.allowHardware
import coil3.toBitmap
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.File
import kotlin.math.sqrt

/** A page of a comic or PDF as a bitmap, for the crop frame and the clippings' images; null when it cannot be had. */
fun interface PageBitmaps {
    suspend fun page(
        itemId: Long,
        kind: ItemKind,
        pageIndex: Int,
        width: Int,
    ): Bitmap?

    /** Whether a page can be drawn without downloading a whole book. */
    suspend fun isHere(
        itemId: Long,
        kind: ItemKind,
    ): Boolean = true

    /** Downloads the book (the user asked); false when that failed. */
    suspend fun fetch(
        itemId: Long,
        kind: ItemKind,
    ): Boolean = true
}

fun cropped(
    page: Bitmap,
    rect: PageRect?,
): Bitmap {
    if (rect == null || rect == PageRect.WHOLE) return page
    val pixels = cropPixels(rect, page.width, page.height)
    return Bitmap.createBitmap(page, pixels.x, pixels.y, pixels.width, pixels.height)
}

private const val MAX_PIXELS = 8_000_000

/**
 * Comic pages come from the downloaded files or the server's page images (through the app's image loader and its
 * cache); PDF pages are drawn on the phone from the book's file, as the server has no page images for them.
 */
class PageImages(
    private val context: Context,
    private val api: MoreaderApi,
    private val loader: ImageLoader,
    private val books: BookRepository,
    private val downloads: LocalDownloads?,
) : PageBitmaps {
    override suspend fun page(
        itemId: Long,
        kind: ItemKind,
        pageIndex: Int,
        width: Int,
    ): Bitmap? =
        try {
            when (kind) {
                ItemKind.Comic -> comic(itemId, pageIndex, width)
                ItemKind.Pdf -> pdf((books.localCopy(itemId, kind) ?: books.prepare(itemId, kind)).file, pageIndex, width)
                else -> null
            }
        } catch (e: CancellationException) {
            throw e
        } catch (_: Exception) {
            null
        } catch (_: OutOfMemoryError) {
            null
        }

    // A comic page is one small request; a PDF page needs the whole book.
    override suspend fun isHere(
        itemId: Long,
        kind: ItemKind,
    ): Boolean = kind != ItemKind.Pdf || books.localCopy(itemId, kind) != null

    override suspend fun fetch(
        itemId: Long,
        kind: ItemKind,
    ): Boolean =
        try {
            books.prepare(itemId, kind)
            true
        } catch (e: CancellationException) {
            throw e
        } catch (_: Exception) {
            false
        }

    private suspend fun comic(
        itemId: Long,
        pageIndex: Int,
        width: Int,
    ): Bitmap? {
        val local = downloads?.directory(itemId)?.let { File(it, DownloadLayout.pageName(pageIndex)) }?.takeIf { it.isFile }
        if (local != null) return withContext(Dispatchers.IO) { decode(local, width) }
        val request =
            ImageRequest
                .Builder(context)
                .data(api.pageUrl(itemId, pageIndex, width).toString())
                .size(width, width * 2)
                // The bitmap is cut up and drawn on: not a hardware one. What is cut from it has a cache of its own
                // ([PictureCache]); the page itself would only push the reader's pages out.
                .allowHardware(false)
                .memoryCachePolicy(CachePolicy.DISABLED)
                .build()
        return (loader.execute(request) as? SuccessResult)?.image?.toBitmap()
    }

    private fun decode(
        file: File,
        width: Int,
    ): Bitmap? {
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeFile(file.path, bounds)
        if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return null
        var sample = 1
        while (bounds.outWidth / (sample * 2) >= width ||
            (bounds.outWidth.toLong() / sample) * (bounds.outHeight / sample) > MAX_PIXELS
        ) {
            sample *= 2
        }
        return BitmapFactory.decodeFile(file.path, BitmapFactory.Options().apply { inSampleSize = sample })
    }

    private suspend fun pdf(
        file: File,
        pageIndex: Int,
        width: Int,
    ): Bitmap? =
        withContext(Dispatchers.IO) {
            ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY).use { descriptor ->
                PdfRenderer(descriptor).use { renderer ->
                    if (pageIndex !in 0 until renderer.pageCount) return@withContext null
                    renderer.openPage(pageIndex).use { page ->
                        val shape = page.height.toDouble() / page.width.coerceAtLeast(1)
                        // A very tall page is drawn narrower rather than over the memory budget.
                        val drawn = minOf(width, sqrt(MAX_PIXELS / shape.coerceAtLeast(0.01)).toInt()).coerceAtLeast(1)
                        val height = (drawn * shape).toInt().coerceAtLeast(1)
                        val bitmap = Bitmap.createBitmap(drawn, height, Bitmap.Config.ARGB_8888)
                        bitmap.eraseColor(Color.WHITE)
                        page.render(bitmap, null, null, PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY)
                        bitmap
                    }
                }
            }
        }
}
