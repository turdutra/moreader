@file:OptIn(ExperimentalReadiumApi::class)

package app.moreader.feature.reader.readium

import android.content.Context
import android.util.Log
import androidx.annotation.StringRes
import app.moreader.feature.reader.ArrivingFile
import app.moreader.feature.reader.BookFormat
import app.moreader.feature.reader.OwnFont
import app.moreader.feature.reader.R
import app.moreader.feature.reader.safety.MarkupSanitizer
import app.moreader.feature.reader.safety.RemoteReferences
import app.moreader.feature.reader.web.TocEntry
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.isActive
import kotlinx.coroutines.withContext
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

/** Why a book did not open: [message] is for the log, [textRes] (with [args]) is what the user reads. */
sealed class BookOpenError(
    val message: String,
    @param:StringRes val textRes: Int,
    val args: List<Any> = emptyList(),
) {
    /** The file is not an EPUB or PDF Readium recognises (corrupt, or another format). */
    class NotSupported(
        message: String,
        format: String,
    ) : BookOpenError(message, R.string.reader_error_not_valid, listOf(format))

    /** The file is protected by DRM: moreader does not open those. */
    class Protected : BookOpenError("This book is protected by DRM.", R.string.reader_error_protected)

    class Unreadable(
        message: String,
    ) : BookOpenError(message, R.string.reader_error_unreadable)
}

/** An opened EPUB or PDF: the Readium publication, plus what the reader chrome needs. */
class ReadiumBook internal constructor(
    val publication: Publication,
    val format: BookFormat,
    /** Pages of a PDF, reading positions of an EPUB (about 1,024 characters each, like Readium's). */
    val positionCount: Int,
    /** The fonts served with it. */
    val ownFonts: List<OwnFont> = emptyList(),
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
        /**
         * The Content-Security-Policy `<meta>` of every (X)HTML page of an EPUB (ADR 0013, amendment).
         *
         * Readium serves the book from `https://readium_package/` and its own scripts, style sheets and fonts
         * from `https://readium_assets/` (`WebViewServer.PACKAGE_HOSTNAME`, `ASSETS_HOSTNAME`, checked in the
         * 3.4.0 binaries). The underscore makes both **invalid CSP host sources** (Chromium: "contains an invalid
         * source ... It will be ignored", checked), so a policy that names them blocks Readium's own files. The
         * policy therefore uses what can be written:
         * - `'self'` is the book's origin: images and media come from the book, a `data:` URI or a `blob:`, never
         *   from another host (this is what stops a tracking pixel, a remote background or a remote `<video>`);
         * - scripts, style sheets and fonts may use `https:`, because Readium's assets cannot be named. What can
         *   answer an `https:` request here is only Readium's own server: the book's script files are emptied by
         *   [sanitizingContainer], its `<script>` elements and handlers are removed by [MarkupSanitizer], inline
         *   scripts and `eval` stay blocked (no `'unsafe-inline'` in `script-src`), and Readium answers every other
         *   host itself (an error response, never the network);
         * - `style-src` needs `'unsafe-inline'` because Readium puts its CSS properties in a `style` attribute
         *   and `<style>` elements (it adds no nonce); CSS cannot run code, and what it can load is limited by
         *   `img-src` and `font-src` and by [RemoteReferences].
         */
        const val PAGE_CSP =
            "default-src 'none'; script-src https:; style-src https: 'unsafe-inline'; " +
                "font-src https: data: blob:; img-src 'self' data: blob:; media-src 'self' data: blob:; " +
                "connect-src 'none'; object-src 'none'; frame-src 'none'; base-uri 'none'; form-action 'none'"

        /**
         * Opens [file] with Readium. The bytes are already on the device (downloaded with the app's
         * HTTP client): Readium reads them through its file resource factory, never over the network.
         * Every HTML page of an EPUB goes through [MarkupSanitizer] first (see [sanitizingContainer]).
         * Readium reads the file on a thread of its own but parses the package and the contents where it is called:
         * the reader opens a book from the main thread, so that is done elsewhere.
         */
        suspend fun open(
            context: Context,
            file: File,
            format: BookFormat,
            /** The book is still on its way: [file] is where it will be, and each part of it is waited for. EPUB only. */
            arriving: ArrivingFile? = null,
            /** The user's own fonts (EPUB): served with the book. */
            ownFonts: List<OwnFont> = emptyList(),
        ): Try<ReadiumBook, BookOpenError> =
            withContext(Dispatchers.Default) {
                val opened =
                    try {
                        parse(context, file, format, arriving, ownFonts)
                    } catch (e: CancellationException) {
                        throw e
                    } catch (e: Exception) {
                        unreadable(e)
                    } catch (e: OutOfMemoryError) {
                        unreadable(e)
                    } catch (e: StackOverflowError) {
                        unreadable(e)
                    }
                // The reader was left meanwhile: nobody gets the book, so nobody would close it.
                if (!isActive) (opened as? Try.Success)?.value?.close()
                opened
            }

        /**
         * A book is whatever file somebody made: one the parsers stumble over (contents nested without end, a table that
         * does not fit in memory, numbers that are none) is a book that cannot be read, not the end of the app.
         */
        private fun unreadable(why: Throwable): Try<ReadiumBook, BookOpenError> {
            Log.w("moreader.reader", "The book cannot be opened", why)
            return Try.failure(BookOpenError.Unreadable("The book file cannot be read."))
        }

        private suspend fun parse(
            context: Context,
            file: File,
            format: BookFormat,
            arriving: ArrivingFile?,
            ownFonts: List<OwnFont>,
        ): Try<ReadiumBook, BookOpenError> {
            require(format == BookFormat.Epub || format == BookFormat.Pdf) { "Readium opens EPUB and PDF only" }
            val zips = arriving?.let { ArrivingArchiveOpener(DefaultArchiveOpener(), it) }
            zips?.prepare()
            val retriever = AssetRetriever(FileResourceFactory(), zips ?: DefaultArchiveOpener(), DefaultFormatSniffer())
            val mediaType = if (format == BookFormat.Epub) MediaType.EPUB else MediaType.PDF
            val asset =
                when (val result = arriving?.withFile { retriever.retrieve(it, mediaType) } ?: retriever.retrieve(file, mediaType)) {
                    is Try.Success -> {
                        result.value
                    }

                    is Try.Failure -> {
                        return Try.failure(
                            if (result.value is AssetRetriever.RetrieveError.Reading) {
                                BookOpenError.Unreadable("The book file cannot be read.")
                            } else {
                                BookOpenError.NotSupported("This file is not a valid ${format.name.uppercase()}.", format.name.uppercase())
                            },
                        )
                    }
                }
            val pdfs = LeanPdfFactory(context.applicationContext)
            val parser =
                CompositePublicationParser(
                    EpubParser(httpClient = NoNetworkHttpClient),
                    PdfParser(context.applicationContext, pdfs),
                )
            val opener = PublicationOpener(parser, emptyList<ContentProtection>())
            val publication =
                when (
                    val result =
                        try {
                            opener.open(
                                asset,
                                allowUserInteraction = false,
                                onCreatePublication = {
                                    if (format == BookFormat.Epub) {
                                        sanitizingContainer(context.getString(R.string.reader_unsafe_section))
                                        if (ownFonts.isNotEmpty()) container = FontContainer(container, ownFonts)
                                    }
                                },
                            )
                        } finally {
                            pdfs.close()
                        }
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
                                    BookOpenError.NotSupported(
                                        "This file is not a valid ${format.name.uppercase()}.",
                                        format.name.uppercase(),
                                    )
                                }
                            },
                        )
                    }
                }
            if (publication.isRestricted) {
                publication.close()
                return Try.failure(BookOpenError.Protected())
            }
            var book: ReadiumBook? = null
            try {
                book = ReadiumBook(publication, format, publication.positions().size, ownFonts.filter(OwnFont::isSafe))
            } finally {
                if (book == null) publication.close()
            }
            return Try.success(book)
        }

        /**
         * The EPUB's resources, with every markup page cleaned before Readium serves it to the WebView: markup is
         * sanitized (and gets [PAGE_CSP] when it is an (X)HTML page), style sheets lose their references to other
         * hosts, and script files are served empty (a book's scripts never run, so they are never needed).
         */
        internal fun Publication.Builder.sanitizingContainer(note: String = MarkupSanitizer.PLACEHOLDER_NOTE) {
            val manifest = this.manifest
            container =
                TransformingContainer(container) { url: Url, resource: Resource ->
                    val link = manifest.linkWithHref(url)
                    val mediaType = link?.mediaType?.toString()
                    val path = url.path.orEmpty()
                    // A page of the book is shown in a web view whatever the book says it is.
                    val page = link != null && link in manifest.readingOrder && mediaType?.startsWith("image/") != true
                    val kind =
                        MarkupSanitizer.kindOfMediaType(mediaType)
                            ?: MarkupSanitizer.kindOfPath(path)
                            ?: MarkupSanitizer.Kind.Html.takeIf { page }
                    when {
                        kind != null -> sanitizing(resource, kind, note)
                        isScript(mediaType, path) -> emptied(resource)
                        isStyleSheet(mediaType, path) -> scrubbing(resource)
                        else -> resource
                    }
                }
        }

        private fun sanitizing(
            resource: Resource,
            kind: MarkupSanitizer.Kind,
            note: String,
        ): Resource =
            TransformingResource(Capped(resource)) { bytes ->
                if (bytes.size > MAX_MARKUP_BYTES) {
                    Try.failure(ReadError.Decoding("A page of this book is too large to be checked."))
                } else {
                    // The policy goes into every (X)HTML page; a standalone SVG or other XML has no head for it
                    // (the sanitizer skips them) and gets its remote references removed instead.
                    Try.success(MarkupSanitizer.sanitizeBytes(bytes, kind, PAGE_CSP, blockRemote = true, note = note))
                }
            }

        /** A script file of the book: served empty. Its `<script>` elements are gone anyway; this keeps `https:` honest. */
        private fun emptied(resource: Resource): Resource = TransformingResource(resource) { Try.success(ByteArray(0)) }

        /** A style sheet of the book, without `@import` and without `url()` that points outside the book. */
        private fun scrubbing(resource: Resource): Resource =
            TransformingResource(Capped(resource)) { bytes ->
                if (bytes.size > MAX_MARKUP_BYTES) {
                    Try.failure(ReadError.Decoding("A style sheet of this book is too large to be checked."))
                } else {
                    // Latin-1 both ways keeps every byte of the file as it is; the rules only look at ASCII.
                    Try.success(RemoteReferences.scrubCss(String(bytes, Charsets.ISO_8859_1)).toByteArray(Charsets.ISO_8859_1))
                }
            }

        /**
         * [inner], of which at most one byte more than [MAX_MARKUP_BYTES] is unpacked: a few kilobytes in the archive can
         * be gigabytes of page, which must not all be in memory before anybody looks at the size.
         */
        private class Capped(
            private val inner: Resource,
        ) : Resource by inner {
            override suspend fun read(range: LongRange?): Try<ByteArray, ReadError> = inner.read(range ?: 0L..MAX_MARKUP_BYTES.toLong())
        }

        private val SCRIPT_TYPES =
            setOf("text/javascript", "application/javascript", "application/x-javascript", "text/ecmascript", "application/ecmascript")

        internal fun isScript(
            mediaType: String?,
            path: String,
        ): Boolean =
            mediaType?.substringBefore(';')?.trim()?.lowercase() in SCRIPT_TYPES ||
                path.substringAfterLast('.', "").lowercase() in setOf("js", "mjs", "cjs")

        internal fun isStyleSheet(
            mediaType: String?,
            path: String,
        ): Boolean =
            mediaType?.substringBefore(';')?.trim()?.lowercase() == "text/css" || path.substringAfterLast('.', "").lowercase() == "css"

        // Large pages are refused rather than shown unchecked: a real chapter is a few hundred KB.
        private const val MAX_MARKUP_BYTES = 16 * 1024 * 1024
    }
}
