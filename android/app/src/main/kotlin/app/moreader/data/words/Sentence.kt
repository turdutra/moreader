package app.moreader.data.words

import java.text.BreakIterator
import java.util.Locale

/** What the server keeps of a sentence. */
const val MAX_SENTENCE = 1_000

private val SPACE = Regex("\\s+")

/**
 * The sentence around [selected], from the text the reader hands over before and after it, with the borders of the book's
 * [language] and at most [MAX_SENTENCE] characters, the selected words among them.
 */
fun sentenceAround(
    before: String,
    selected: String,
    after: String,
    language: String?,
): String {
    val head = before.replace(SPACE, " ")
    val word = selected.replace(SPACE, " ")
    val tail = after.replace(SPACE, " ")
    val text = head + word + tail
    val from = head.length
    val to = from + word.length
    val borders = BreakIterator.getSentenceInstance(language?.let(Locale::forLanguageTag) ?: Locale.ROOT)
    borders.setText(text)
    // The sentence that begins at or before the first letter of the selection, to the end of the one with its last.
    val inside = from + word.indexOfFirst { !it.isWhitespace() }.coerceAtLeast(0)
    var start = if (inside >= text.length) text.length else borders.preceding(inside + 1)
    if (start == BreakIterator.DONE) start = 0
    val last = (from + word.trimEnd().length - 1).coerceIn(0, maxOf(0, text.length - 1))
    var end = if (text.isEmpty()) 0 else borders.following(last)
    if (end == BreakIterator.DONE) end = text.length
    if (end - start > MAX_SENTENCE) {
        // A sentence without end: a window around the selection, which stays whole as far as it fits.
        val room = (MAX_SENTENCE - (to - from)).coerceAtLeast(0) / 2
        start = maxOf(start, from - room)
        end = minOf(end, start + MAX_SENTENCE)
        start = maxOf(0, minOf(start, end - MAX_SENTENCE))
    }
    return text.substring(start, end).trim().take(MAX_SENTENCE)
}
