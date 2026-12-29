@file:OptIn(InternalReadiumApi::class)

package app.moreader.feature.reader.readium

import android.content.Context
import android.graphics.Bitmap
import android.os.ParcelFileDescriptor
import com.shockwave.pdfium.PdfiumCore
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.readium.adapter.pdfium.document.PdfiumDocument
import org.readium.adapter.pdfium.document.PdfiumDocumentFactory
import org.readium.r2.shared.InternalReadiumApi
import org.readium.r2.shared.util.Try
import org.readium.r2.shared.util.data.ReadTry
import org.readium.r2.shared.util.pdf.PdfDocument
import org.readium.r2.shared.util.pdf.PdfDocumentFactory
import org.readium.r2.shared.util.resource.Resource
import java.io.Closeable
import java.io.File
import java.io.IOException
import kotlin.reflect.KClass

/**
 * Opens a PDF for Readium's parser, without two things Readium does each time and the reader never uses: a hash of the
 * whole file, and a picture of the first page as large as the page is on paper at the density of the screen. On a phone
 * of 420 dpi that is 3472 x 4910 pixels for A4, 68 MB, drawn before anything is shown and kept while the book is open.
 */
internal class LeanPdfFactory(
    context: Context,
) : PdfDocumentFactory<PdfDocument>,
    Closeable {
    private val readium = PdfiumDocumentFactory(context)
    private val opened = mutableListOf<PdfDocument>()
    private val core by lazy { PdfiumCore(context) }

    override val documentType: KClass<PdfDocument> = PdfDocument::class

    override suspend fun open(
        resource: Resource,
        password: String?,
    ): ReadTry<PdfDocument> {
        val document = resource.sourceUrl?.toFile()?.let { openFile(it, password) }
        if (document != null) return Try.success(kept(document))
        // Whatever this is: as Readium would, and with its error.
        return when (val again = readium.open(resource, password)) {
            is Try.Success -> Try.success(kept(again.value))
            is Try.Failure -> Try.failure(again.value)
        }
    }

    private fun kept(document: PdfDocument) = WithoutCover(document).also { opened += it }

    /** Readium's parser leaves the documents it has read open; the page view opens its own. */
    override fun close() {
        opened.forEach { it.close() }
        opened.clear()
    }

    private suspend fun openFile(
        file: File,
        password: String?,
    ): PdfDocument? =
        withContext(Dispatchers.IO) {
            try {
                val document = core.newDocument(ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY), password)
                PdfiumDocument(core, document, identifier = null, pageCount = core.getPageCount(document))
            } catch (e: CancellationException) {
                throw e
            } catch (_: IOException) {
                null
            } catch (_: RuntimeException) {
                null
            }
        }
}

/** [document], which draws no picture of its first page. */
internal class WithoutCover(
    private val document: PdfDocument,
) : PdfDocument by document {
    override suspend fun cover(context: Context): Bitmap? = null
}
