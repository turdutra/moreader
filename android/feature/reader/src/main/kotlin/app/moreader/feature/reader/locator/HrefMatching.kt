package app.moreader.feature.reader.locator

import java.net.URLDecoder

/**
 * Chapter hrefs as the clients write them: the path inside the zip, decoded (`OEBPS/ch 2.xhtml`;
 * foliate-js calls it `section.id`). Readium's own URLs are percent-encoded relative URLs, and an
 * older client might have stored a leading `/` or `./`, so two hrefs are compared after this.
 */
fun normalizeHref(href: String): String {
    var s = href.trim()
    val cut = s.indexOfAny(charArrayOf('#', '?'))
    if (cut >= 0) s = s.substring(0, cut)
    s = decodePercent(s)
    while (s.startsWith("./")) s = s.removePrefix("./")
    return s.trimStart('/')
}

fun sameChapter(
    a: String,
    b: String,
): Boolean = normalizeHref(a) == normalizeHref(b)

/** Percent-decoding that leaves `+` alone (it is not a space in a path) and survives a stray `%`. */
private fun decodePercent(s: String): String =
    if ('%' !in s) {
        s
    } else {
        try {
            URLDecoder.decode(s.replace("+", "%2B"), "UTF-8")
        } catch (_: IllegalArgumentException) {
            s
        }
    }
