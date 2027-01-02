package app.moreader.feature.reader

import java.io.File

/** A font of the user's own, on this phone. */
data class OwnFont(
    /** Its id on the server. */
    val id: String,
    val name: String,
    val file: File,
) {
    /** `ttf`, `otf` or `woff2`, from the file. */
    val extension: String get() = file.extension.lowercase()

    /** What the page's CSS calls it. */
    val family: String get() = family(id)

    /** The name it is served under: nothing of the user's words is in an address or a style sheet. */
    val path: String get() = "$id.$extension"

    val mimeType: String
        get() =
            when (extension) {
                "otf" -> "font/otf"
                "woff2" -> "font/woff2"
                else -> "font/ttf"
            }

    companion object {
        fun family(id: String) = "moreader-own-$id"

        private val SAFE = Regex("[A-Za-z0-9-]{1,64}\\.(ttf|otf|woff2)")

        /** Only such a font goes into a page: the id is the server's word. */
        fun isSafe(font: OwnFont): Boolean = SAFE.matches(font.path)
    }
}

/** The user's own fonts, as the settings sheet offers them. Null actions are not offered. */
data class OwnFonts(
    val fonts: List<OwnFont> = emptyList(),
    /** False until it was read which there are: an EPUB gets its fonts when it opens, and would open again for them. */
    val known: Boolean = true,
    /** A font picked from the phone's files. */
    val onAdd: ((android.net.Uri) -> Unit)? = null,
    val onDelete: ((OwnFont) -> Unit)? = null,
    /** Why the last add or delete did not work, already in the app's language. */
    val problem: String? = null,
)
