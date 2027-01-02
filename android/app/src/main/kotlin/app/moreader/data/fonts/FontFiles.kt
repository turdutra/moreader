package app.moreader.data.fonts

import java.io.File
import java.io.InputStream

/** What the server takes. */
const val MAX_FONT_BYTES = 5L * 1024 * 1024
const val MAX_FONTS = 10

/** `ttf`, `otf` or `woff2` by the file's first bytes; null: none of them. */
fun fontKind(file: File): String? {
    val head = ByteArray(4)
    val read = file.inputStream().use { it.read(head) }
    if (read < 4) return null
    return when (String(head, Charsets.ISO_8859_1)) {
        "\u0000\u0001\u0000\u0000", "true" -> "ttf"
        "OTTO" -> "otf"
        "wOF2" -> "woff2"
        else -> null
    }
}

/** [source] into [target]; false (and nothing left) when it is larger than [most]. */
fun copyBounded(
    source: InputStream,
    target: File,
    most: Long = MAX_FONT_BYTES,
): Boolean {
    var total = 0L
    var whole = true
    target.outputStream().use { out ->
        val buffer = ByteArray(64 * 1024)
        while (true) {
            val n = source.read(buffer)
            if (n < 0) break
            total += n
            if (total > most) {
                whole = false
                break
            }
            out.write(buffer, 0, n)
        }
    }
    if (!whole) target.delete()
    return whole
}
