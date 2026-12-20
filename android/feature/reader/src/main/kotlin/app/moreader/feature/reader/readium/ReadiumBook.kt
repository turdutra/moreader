@file:OptIn(ExperimentalReadiumApi::class)

package app.moreader.feature.reader.readium

import android.content.Context
import app.moreader.feature.reader.BookFormat
import app.moreader.feature.reader.safety.MarkupSanitizer
import app.moreader.feature.reader.web.TocEntry
import org.readium.adapter.pdfium.document.PdfiumDocumentFactory
import org.readium.r2.shared.ExperimentalReadiumApi
import org.readium.r2.shared.publication.Link
import org.readium.r2.shared.publication.Publication
import org.readium.r2.shared.publication.protection.ContentProtection
import org.readium.r2.shared.publication.services.isRestricted
import org.readium.r2.shared.publication.services.positions
import org.readium.r2.shared.util.DebugError
import org.readium.r2.shared.util.Try
import org.readium.r2.shared.util.Url
import org.readium.r2.shared.util.asset.AssetRetriever
import org.readium.r2.shared.util.asset.DefaultArchiveOpener
import org.readium.r2.shared.util.asset.DefaultFormatSniffer
import org.readium.r2.shared.util.data.ReadError
import org.readium.r2.shared.util.file.FileResourceFactory
import org.readium.r2.shared.util.http.HttpClient
import org.readium.r2.shared.util.http.HttpError
import org.readium.r2.shared.util.http.HttpRequest
import org.readium.r2.shared.util.http.HttpStreamResponse
import org.readium.r2.shared.util.http.HttpTry
import org.readium.r2.shared.util.mediatype.MediaType
import org.readium.r2.shared.util.resource.Resource
import org.readium.r2.shared.util.resource.TransformingContainer
import org.readium.r2.shared.util.resource.TransformingResource
import org.readium.r2.streamer.PublicationOpener
import org.readium.r2.streamer.parser.CompositePublicationParser
import org.readium.r2.streamer.parser.epub.EpubParser
import org.readium.r2.streamer.parser.pdf.PdfParser
import java.io.File

/**
 * Readium's own HTTP layer, replaced by one that refuses everything. Readium only uses it to fetch
 * resources a book names by absolute URL (a remote image or style sheet inside an EPUB); its default
 * client would do that with a second, unauthenticated stack the app's cleartext guard never sees.
 * The books are local files the app downloaded with its own client, and a book has no business
 * reaching the network (ADR 0013).
 */
internal object NoNetworkHttpClient : HttpClient {
    override suspend fun stream(request: HttpRequest): HttpTry<HttpStreamResponse> =
        Try.failure(HttpError.Unreachable(DebugError("moreader never loads remote resources of a book")))
}

/** Why a book did not open. The text is for the user ([message]) and for the log. */
sealed class BookOpenError(
    val message: String,
) {
    /** The file is not an EPUB or PDF Readium recognises (corrupt, or another format). */
    class NotSupported(
        message: String,
    ) : BookOpenError(message)

    /** The file is protected by DRM: moreader does not open those. */
    class Protected : BookOpenError("This book is protected by DRM.")

    class Unreadable(
        message: String,
    ) : BookOpenError(message)
}

/** An opened EPUB or PDF: the Readium publication, plus what the reader chrome needs. */
class ReadiumBook internal constructor(
    val publication: Publication,
    val format: BookFormat,
    /** Pages of a PDF, reading positions of an EPUB (about 1,024 characters each, like Readium's). */
    val positionCount: Int,
) {
    val title: String? get() = publication.metadata.title

    private val links = HashMap<String, Link>()

    /** The table of contents, flattened to what the chrome shows. */
    val toc: List<TocEntry> =
        publication.tableOfContents.mapNotNull { it.toEntry() }

    private fun Link.toEntry(): TocEntry? {
        val key = url().toString()
        links[key] = this
        return TocEntry(
            label = title?.trim()?.takeIf { it.isNotEmpty() } ?: "—",
            href = key,
            children = children.mapNotNull { it.toEntry() },
        )
    }

    /** The link a table-of-contents entry came from. */
    fun linkOf(entry: TocEntry): Link? = links[entry.href]

    fun close() = publication.close()

    companion object {
        /** The CSP added to every EPUB page: scripts only from Readium's own assets host. */
        const val PAGE_CSP =
            "script-src https://readium_assets; connect-src 'none'; object-src 'none'; " +
                "frame-src 'none'; base-uri 'none'; form-action 'none'"

        /**
         * Opens [file] with Readium. The bytes are already on the device (downloaded with the app's
         * HTTP client): Readium reads them through its file resource factory, never over the network.
         * Every HTML page of an EPUB goes through [MarkupSanitizer] first (see [sanitizingContainer]).
         */
        suspend fun open(
            context: Context,
            file: File,
            format: BookFormat,
        ): Try<ReadiumBook, BookOpenError> {
            require(format == BookFormat.Epub || format == BookFormat.Pdf) { "Readium opens EPUB and PDF only" }
            val retriever = AssetRetriever(FileResourceFactory(), DefaultArchiveOpener(), DefaultFormatSniffer())
            val mediaType = if (format == BookFormat.Epub) MediaType.EPUB else MediaType.PDF
            val asset =
                when (val result = retriever.retrieve(file, mediaType)) {
                    is Try.Success -> {
                        result.value
                    }

                    is Try.Failure -> {
                        return Try.failure(
                            if (result.value is AssetRetriever.RetrieveError.Reading) {
                                BookOpenError.Unreadable("The book file cannot be read.")
                            } else {
                                BookOpenError.NotSupported("This file is not a valid ${format.name.uppercase()}.")
                            },
                        )
                    }
                }
            val parser =
                CompositePublicationParser(
                    EpubParser(httpClient = NoNetworkHttpClient),
                    PdfParser(context.applicationContext, PdfiumDocumentFactory(context.applicationContext)),
                )
            val opener = PublicationOpener(parser, emptyList<ContentProtection>())
            val publication =
                when (
                    val result =
                        opener.open(
                            asset,
                            allowUserInteraction = false,
                            onCreatePublication = { if (format == BookFormat.Epub) sanitizingContainer() },
                        )
                ) {
                    is Try.Success -> {
                        result.value
                    }

                    is Try.Failure -> {
                        return Try.failure(
                            when (result.value) {
                                is PublicationOpener.OpenError.Reading -> {
                                    BookOpenError.Unreadable("The book file cannot be read.")
                                }

                                is PublicationOpener.OpenError.FormatNotSupported -> {
                                    BookOpenError.NotSupported("This file is not a valid ${format.name.uppercase()}.")
                                }
                            },
                        )
                    }
                }
            if (publication.isRestricted) {
                publication.close()
                return Try.failure(BookOpenError.Protected())
            }
            val positions = publication.positions().size
            return Try.success(ReadiumBook(publication, format, positions))
        }

        /** The EPUB's resources, with every markup page cleaned before Readium serves it to the WebView. */
        internal fun Publication.Builder.sanitizingContainer() {
            val manifest = this.manifest
            container =
                TransformingContainer(container) { url: Url, resource: Resource ->
                    val kind =
                        MarkupSanitizer.kindOfMediaType(manifest.linkWithHref(url)?.mediaType?.toString())
                            ?: MarkupSanitizer.kindOfPath(url.path.orEmpty())
                    if (kind == null) resource else sanitizing(resource, kind)
                }
        }

        private fun sanitizing(
            resource: Resource,
            kind: MarkupSanitizer.Kind,
        ): Resource =
            TransformingResource(resource) { bytes ->
                val csp = if (kind == MarkupSanitizer.Kind.Html || bytes.looksLikeHtmlPage()) PAGE_CSP else null
                if (bytes.size > MAX_MARKUP_BYTES) {
                    Try.failure(ReadError.Decoding("A page of this book is too large to be checked."))
                } else {
                    Try.success(MarkupSanitizer.sanitizeBytes(bytes, kind, csp))
                }
            }

        // Large pages are refused rather than shown unchecked: a real chapter is a few hundred KB.
        private const val MAX_MARKUP_BYTES = 16 * 1024 * 1024
    }
}

/** A page with an `<html` root gets the CSP; a standalone `<svg>` document has no head to hold it. */
private fun ByteArray.looksLikeHtmlPage(): Boolean {
    val head = String(this, 0, minOf(size, 4096), Charsets.ISO_8859_1).lowercase()
    return "<html" in head
}
