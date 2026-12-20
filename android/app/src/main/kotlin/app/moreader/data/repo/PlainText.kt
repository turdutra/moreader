package app.moreader.data.repo

import androidx.core.text.HtmlCompat

/**
 * Descriptions from metadata providers may carry HTML (`<p>`, `<br>`, entities). The app shows
 * plain text: tags go, paragraph breaks stay, entities are decoded.
 */
fun plainText(raw: String): String {
    if (!raw.contains('<') && !raw.contains('&')) return raw.trim()
    val text = HtmlCompat.fromHtml(raw, HtmlCompat.FROM_HTML_MODE_LEGACY).toString()
    return text.replace(Regex("[\u00A0\uFFFC]"), " ").replace(Regex("\n{3,}"), "\n\n").trim()
}
