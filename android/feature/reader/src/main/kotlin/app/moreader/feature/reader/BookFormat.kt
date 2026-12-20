package app.moreader.feature.reader

/** Which engine opens a format (ADR 0013). */
enum class ReaderEngine {
    /** The Readium Kotlin toolkit: native navigators for EPUB and PDF. */
    Readium,

    /** foliate-js in a locked-down WebView: the formats Readium cannot open. */
    Foliate,
}

/** The ebook formats the reader opens. The server calls them `epub`, `pdf`, `mobi` and `fb2`. */
enum class BookFormat(
    val engine: ReaderEngine,
    /** The name and MIME type foliate-js is given (it sniffs the bytes, but `.fb2` is told by name). */
    val fileName: String,
    val mimeType: String,
) {
    Epub(ReaderEngine.Readium, "book.epub", "application/epub+zip"),
    Pdf(ReaderEngine.Readium, "book.pdf", "application/pdf"),
    Mobi(ReaderEngine.Foliate, "book.mobi", "application/x-mobipocket-ebook"),
    Fb2(ReaderEngine.Foliate, "book.fb2", "application/x-fictionbook+xml"),
    ;

    /** PDFs are a fixed grid of pages: no font, margin or theme settings apply to them. */
    val isReflowable: Boolean get() = this != Pdf
}

/** The file name and MIME type foliate-js is given for a book (`FileHint` of the web client's `epub.ts`). */
data class FileHint(
    val name: String,
    val mimeType: String,
)

/**
 * foliate-js tells MOBI and FB2 apart by content, except a zipped FB2, which it only knows by name or
 * type. [sourceName] is the name the server has for the file (`story.fb2.zip`, `book.azw3`).
 */
fun BookFormat.foliateHint(sourceName: String): FileHint {
    val lower = sourceName.lowercase()
    return when {
        this == BookFormat.Fb2 && (lower.endsWith(".fb2.zip") || lower.endsWith(".fbz")) -> {
            FileHint("book.fb2.zip", "application/x-zip-compressed-fb2")
        }

        else -> {
            FileHint(fileName, mimeType)
        }
    }
}
