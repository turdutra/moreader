package app.moreader.data.phone

import app.moreader.data.model.ItemKind
import java.io.File
import java.io.RandomAccessFile

/** A kind of file the app can read from the phone, with the extension the copy gets. */
data class PhoneFormat(
    val kind: ItemKind,
    val extension: String,
) {
    companion object {
        private val EXTENSIONS =
            mapOf(
                "epub" to ItemKind.Epub,
                "pdf" to ItemKind.Pdf,
                "mobi" to ItemKind.Mobi,
                "azw" to ItemKind.Mobi,
                "azw3" to ItemKind.Mobi,
                "fb2" to ItemKind.Fb2,
                "fbz" to ItemKind.Fb2,
                "cbz" to ItemKind.Comic,
                "cbr" to ItemKind.Comic,
                "m4b" to ItemKind.Audio,
                "m4a" to ItemKind.Audio,
                "mp3" to ItemKind.Audio,
                "flac" to ItemKind.Audio,
                "ogg" to ItemKind.Audio,
                "opus" to ItemKind.Audio,
            )

        private val MIME_TYPES =
            mapOf(
                "application/epub+zip" to "epub",
                "application/pdf" to "pdf",
                "application/x-mobipocket-ebook" to "mobi",
                "application/vnd.amazon.ebook" to "azw3",
                "application/vnd.amazon.mobi8-ebook" to "azw3",
                "application/x-fictionbook+xml" to "fb2",
                "application/x-fictionbook" to "fb2",
                "application/x-zip-compressed-fb2" to "fb2.zip",
                "application/x-cbz" to "cbz",
                "application/vnd.comicbook+zip" to "cbz",
                "application/x-cbr" to "cbr",
                "application/vnd.comicbook-rar" to "cbr",
                "audio/mpeg" to "mp3",
                "audio/mp3" to "mp3",
                "audio/mp4" to "m4a",
                "audio/x-m4a" to "m4a",
                "audio/m4a" to "m4a",
                "audio/x-m4b" to "m4b",
                "audio/m4b" to "m4b",
                "audio/flac" to "flac",
                "audio/x-flac" to "flac",
                "audio/ogg" to "ogg",
                "audio/opus" to "opus",
            )

        /** The extension of [name] as far as it says what the file is (`fb2.zip` counts as one). */
        private fun extensionOf(name: String): String? {
            val lower = name.lowercase()
            if (lower.endsWith(".fb2.zip")) return "fb2.zip"
            val extension = lower.substringAfterLast('.', "")
            return extension.takeIf { it in EXTENSIONS }
        }

        /** By name, else by the type the other app gave, else by the first bytes; null when it is nothing we open. */
        fun detect(
            name: String,
            mimeType: String?,
            file: File,
        ): PhoneFormat? {
            val extension = extensionOf(name) ?: MIME_TYPES[mimeType?.lowercase()] ?: sniff(file) ?: return null
            val kind = if (extension == "fb2.zip") ItemKind.Fb2 else EXTENSIONS.getValue(extension)
            return PhoneFormat(kind, extension)
        }

        private fun sniff(file: File): String? {
            val head = ByteArray(128)
            val length = RandomAccessFile(file, "r").use { it.read(head) }.coerceAtLeast(0)
            val text = String(head, 0, length, Charsets.ISO_8859_1)
            return when {
                text.startsWith("%PDF") -> "pdf"
                text.startsWith("PK") && "mimetypeapplication/epub+zip" in text -> "epub"
                length >= 68 && text.substring(60, 68) == "BOOKMOBI" -> "mobi"
                text.startsWith("ID3") -> "mp3"
                text.startsWith("fLaC") -> "flac"
                text.startsWith("OggS") -> "ogg"
                length >= 12 && text.substring(4, 8) == "ftyp" && text.substring(8, 11) in setOf("M4A", "M4B") -> "m4b"
                "<FictionBook" in text -> "fb2"
                else -> null
            }
        }
    }
}
