package app.moreader.feature.reader.pdf

import java.text.BreakIterator
import java.text.Normalizer
import java.util.Locale

// The words of a PDF page: finding a quoted passage again, quoting one, and cutting a page into sentences. Pure.
// A highlight is the same on the web (`textAnchor.ts`, pdf.js) and here (PDFium): the two extract a page slightly
// differently (line breaks, hyphens, ligatures), so matching ignores all of that.

/** Characters of context kept on each side of a highlight, as the web's `CONTEXT_CHARS`. */
internal const val CONTEXT_CHARS = 40

/** A quoted passage with what stands around it; [progression] is where it starts on its page, 0 to 1. */
internal data class PageQuote(
    val before: String,
    val highlight: String,
    val after: String,
    val progression: Double,
)

/** The marks PDFium writes where a word was broken at the end of a line. */
private const val BROKEN_WORD = '\u0002'
private const val BROKEN_WORD_TOO = '\ufffe'

/** Not a part of the words: white space, hyphens of any kind (a word broken over a line), control characters. */
private fun isNoise(c: Int): Boolean =
    Character.isWhitespace(c) ||
        Character.isSpaceChar(c) ||
        Character.isISOControl(c) ||
        c == '-'.code ||
        c == 0x00ad ||
        c == 0x2010 ||
        c == 0x2011 ||
        c == 0x200b ||
        c == BROKEN_WORD_TOO.code

/** The letters of a text without the noise, and where in the text each of them came from. */
private class Squeezed(
    val text: String,
    val at: IntArray,
)

private fun squeeze(
    source: String,
    ignoreCase: Boolean = false,
): Squeezed {
    val out = StringBuilder(source.length)
    var at = IntArray(source.length + 8)
    var i = 0
    while (i < source.length) {
        val c = source.codePointAt(i)
        val width = Character.charCount(c)
        if (!isNoise(c)) {
            // Ligatures become their letters, accented letters fall apart, the same on both sides.
            val plain =
                if (c < 0x80) source.substring(i, i + 1) else Normalizer.normalize(source.substring(i, i + width), Normalizer.Form.NFKD)
            for (letter in plain) {
                if (isNoise(letter.code)) continue
                if (out.length == at.size) at = at.copyOf(at.size * 2)
                at[out.length] = i
                out.append(if (ignoreCase) letter.lowercaseChar() else letter)
            }
        }
        i += width
    }
    return Squeezed(out.toString(), at)
}

private fun sharedSuffix(
    a: String,
    b: String,
): Int {
    var n = 0
    while (n < a.length && n < b.length && a[a.length - 1 - n] == b[b.length - 1 - n]) n++
    return n
}

private fun sharedPrefix(
    a: String,
    b: String,
): Int = a.commonPrefixWith(b).length

/**
 * Where `highlight` stands in [page] (indexes of [page]): of the places where it occurs, the one whose context fits best,
 * then the one nearest to [progression]. Null when the words are not there. The web's `findQuote`.
 */
internal fun findQuote(
    page: String,
    before: String,
    highlight: String,
    after: String,
    progression: Double?,
    ignoreCase: Boolean = false,
): IntRange? {
    val needle = squeeze(highlight, ignoreCase).text
    if (needle.isEmpty()) return null
    val hay = squeeze(page, ignoreCase)
    val lead = squeeze(before, ignoreCase).text
    val trail = squeeze(after, ignoreCase).text
    val wanted = (progression ?: 0.0) * hay.text.length
    var best = -1
    var bestScore = -1
    var bestOff = Double.MAX_VALUE
    var i = hay.text.indexOf(needle)
    while (i >= 0) {
        val score =
            sharedSuffix(hay.text.substring(maxOf(0, i - lead.length), i), lead) +
                sharedPrefix(hay.text.substring(i + needle.length, minOf(hay.text.length, i + needle.length + trail.length)), trail)
        val off = kotlin.math.abs(i - wanted)
        if (score > bestScore || (score == bestScore && off < bestOff)) {
            best = i
            bestScore = score
            bestOff = off
        }
        i = hay.text.indexOf(needle, i + 1)
    }
    if (best < 0) return null
    val start = hay.at[best]
    val last = hay.at[best + needle.length - 1]
    return start until last + Character.charCount(page.codePointAt(last))
}

private val SPACES = Regex("\\s+")

/** A piece of a page as it is read and stored: one space for white space, a hyphen where a word was broken. */
internal fun cleanText(raw: String): String =
    buildString(raw.length) {
        for (c in raw) {
            when {
                c == BROKEN_WORD || c == BROKEN_WORD_TOO -> append('-')
                Character.isWhitespace(c) -> append(' ')
                Character.isISOControl(c) -> Unit
                else -> append(c)
            }
        }
    }.replace(SPACES, " ")

/** The passage [range] of [page] with its context, as the web's `quoteOf`. */
internal fun quoteOf(
    page: String,
    range: IntRange,
    context: Int = CONTEXT_CHARS,
): PageQuote {
    val start = range.first.coerceIn(0, page.length)
    val end = (range.last + 1).coerceIn(start, page.length)
    return PageQuote(
        before = cleanText(page.substring(maxOf(0, start - context * 2), start)).takeLast(context),
        highlight = cleanText(page.substring(start, end)).trim(),
        after = cleanText(page.substring(end, minOf(page.length, end + context * 2))).take(context),
        progression = if (page.isEmpty()) 0.0 else start.toDouble() / page.length,
    )
}

/**
 * The part of [selected] that stands on [page]: the whole of it, or, for a selection that goes on over the page border,
 * the words up to the end of this page.
 */
internal fun partOnPage(
    page: String,
    selected: String,
): String {
    if (findQuote(page, "", selected, "", null) != null) return selected
    val words = selected.split(SPACES).filter { it.isNotEmpty() }
    for (count in words.size - 1 downTo 1) {
        val part = words.take(count).joinToString(" ")
        if (findQuote(page, "", part, "", null) != null) return part
    }
    return selected
}

/** The lines of a passage, each with where it starts in the page: a search finds one line wherever the page puts it. */
internal fun linesOf(
    page: String,
    range: IntRange,
): List<Pair<Int, String>> {
    val lines = ArrayList<Pair<Int, String>>()
    var start = range.first.coerceAtLeast(0)
    val end = minOf(page.length, range.last + 1)

    fun add(
        from: Int,
        to: Int,
    ) {
        var a = from
        var b = to
        while (a < b && (page[a].isWhitespace() || page[a].isISOControl())) a++
        while (b > a && (page[b - 1].isWhitespace() || page[b - 1].isISOControl() || page[b - 1] == BROKEN_WORD_TOO)) b--
        if (b > a) lines += a to page.substring(a, b)
    }
    for (i in start until end) {
        if (page[i] == '\n' || page[i] == '\r' || page[i] == BROKEN_WORD || page[i] == BROKEN_WORD_TOO) {
            add(start, i)
            start = i + 1
        }
    }
    add(start, end)
    return lines
}

/** One sentence of a page: where it is (indexes of the page), what is said, and whether it ends on this page. */
internal data class PageSentence(
    val start: Int,
    val end: Int,
    val spoken: String,
    val finished: Boolean,
)

/** A line that only numbers the page: read aloud it would break the sentence that goes over the border. */
private val PAGE_NUMBER = Regex("[\\s\\-–—]*(\\d{1,5}|[ivxlc]{1,7})[\\s\\-–—]*")

private val ENDS = charArrayOf('.', '!', '?', '…', ':', '。', '！', '？')
private val CLOSERS = charArrayOf('"', '\'', '”', '’', '»', ')', ']')

private fun lineBreak(c: Char) = c == '\n' || c == '\r'

/** The first and last line of the page, when they are only its number, are left out. */
private fun textRange(page: String): IntRange {
    var from = 0
    var to = page.length
    val first = page.indexOfFirst(::lineBreak)
    if (first > 0 && PAGE_NUMBER.matches(page.substring(0, first))) from = first
    val trimmed = page.trimEnd()
    val last = trimmed.indexOfLast(::lineBreak)
    if (last > from && PAGE_NUMBER.matches(trimmed.substring(last + 1))) to = last
    return from until to
}

/** The sentences of a page in reading order. A word broken at the end of a line is said as one word. */
internal fun sentencesOf(
    page: String,
    locale: Locale,
): List<PageSentence> {
    val text = StringBuilder()
    val at = ArrayList<Int>(page.length)
    val range = textRange(page)
    var i = range.first
    while (i <= range.last) {
        val c = page[i]
        val broken = c == BROKEN_WORD || c == BROKEN_WORD_TOO
        if (broken || ((c == '-' || c == '\u00ad' || c == '\u2010') && text.lastOrNull()?.isLetter() == true)) {
            var next = i + 1
            while (next <= range.last && (page[next] == '\r' || page[next] == '\n' || page[next] == ' ')) next++
            val wrapped = broken || (i + 1 <= range.last && lineBreak(page[i + 1]))
            if (wrapped && next <= range.last && page[next].isLowerCase()) {
                i = next
                continue
            }
        }
        val out = if (c.isWhitespace() || Character.isISOControl(c)) ' ' else c
        if (!(out == ' ' && (text.isEmpty() || text.last() == ' '))) {
            text.append(if (broken) '-' else out)
            at += i
        }
        i++
    }
    if (text.isEmpty()) return emptyList()
    val sentences = ArrayList<PageSentence>()
    val breaks = BreakIterator.getSentenceInstance(locale)
    breaks.setText(text.toString())
    var start = breaks.first()
    var end = breaks.next()
    while (end != BreakIterator.DONE) {
        var a = start
        var b = end
        while (a < b && text[a] == ' ') a++
        while (b > a && text[b - 1] == ' ') b--
        val spoken = text.substring(a, b)
        if (spoken.any { it.isLetterOrDigit() }) {
            val stop = spoken.trimEnd(*CLOSERS).lastOrNull()
            sentences += PageSentence(at[a], at[b - 1] + 1, spoken, finished = stop != null && stop in ENDS)
        }
        start = end
        end = breaks.next()
    }
    // Only the last one can go on: a heading without a full stop in the middle of a page is read as it is.
    return sentences.mapIndexed { index, sentence -> if (index < sentences.lastIndex) sentence.copy(finished = true) else sentence }
}
