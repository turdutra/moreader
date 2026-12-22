package app.moreader.data.lang

import java.text.Normalizer
import java.util.Locale

/*
 * Normalising words the way the server does when it builds a dictionary (ADR 0020, the `dictionary` crate's
 * `text.rs`): NFC, typographic apostrophes become `'`, soft hyphens go, split at white space, dashes and ellipses,
 * punctuation trimmed from each word, lower case. A different rule here would miss entries that are there.
 */

/** The longest selection that is looked up, in characters, and the most words. */
const val MAX_QUERY_CHARS = 200
const val MAX_QUERY_WORDS = 12

/** "Look up" is for a word or a short expression: the most words of a selection that has it. */
const val LOOK_UP_MAX_WORDS = 3

/** The same for a language written without spaces, in characters. */
const val LOOK_UP_MAX_CHARS_UNSPACED = 8

private val UNSPACED_LANGUAGES = setOf("ja", "zh", "yue", "th", "lo", "km", "my")

private val UNSPACED_SCRIPTS =
    setOf(
        Character.UnicodeScript.HAN,
        Character.UnicodeScript.HIRAGANA,
        Character.UnicodeScript.KATAKANA,
        Character.UnicodeScript.THAI,
        Character.UnicodeScript.LAO,
        Character.UnicodeScript.KHMER,
        Character.UnicodeScript.MYANMAR,
    )

/** Mostly in a script without spaces between words, whatever the book says its language is. */
private fun unspaced(text: String): Boolean {
    val letters = text.codePoints().toArray().filter(Character::isLetter)
    return letters.count { Character.UnicodeScript.of(it) in UNSPACED_SCRIPTS } * 2 > letters.size
}

/** Whether a selection in a book of [language] is short enough to have "Look up". */
fun canLookUp(
    text: String,
    language: String?,
): Boolean {
    val words = LookupQuery.parse(text)?.words ?: return false
    if (primaryLanguage(language) !in UNSPACED_LANGUAGES && !unspaced(text)) return words.size <= LOOK_UP_MAX_WORDS
    val length = words.sumOf { it.shown.codePointCount(0, it.shown.length) }
    return length <= LOOK_UP_MAX_CHARS_UNSPACED
}

/** One word of a selection: as selected, and as it is looked up. */
data class Word(
    val shown: String,
    val key: String,
)

fun words(text: String): List<Word> {
    val clean =
        Normalizer
            .normalize(text, Normalizer.Form.NFC)
            .replace("­", "")
            .replace('‘', '\'')
            .replace('’', '\'')
            .replace('ʼ', '\'')
    val result = mutableListOf<Word>()
    val current = StringBuilder()

    fun finish() {
        val word = trimPunctuation(current.toString())
        current.setLength(0)
        if (word.isNotEmpty()) result += Word(word, word.lowercase(Locale.ROOT))
    }
    for (c in clean) {
        if (c.isWhitespace() || Character.isSpaceChar(c) || c.isISOControl() || c == '–' || c == '—' || c == '…') {
            finish()
        } else {
            current.append(c)
        }
    }
    finish()
    return result
}

private fun isWordPoint(point: Int): Boolean =
    Character.isAlphabetic(point) ||
        when (Character.getType(point).toByte()) {
            Character.DECIMAL_DIGIT_NUMBER, Character.LETTER_NUMBER, Character.OTHER_NUMBER,
            Character.NON_SPACING_MARK, Character.COMBINING_SPACING_MARK, Character.ENCLOSING_MARK,
            -> true

            else -> false
        }

private fun trimPunctuation(word: String): String {
    var start = 0
    var end = word.length
    while (start < end) {
        val point = word.codePointAt(start)
        if (isWordPoint(point)) break
        start += Character.charCount(point)
    }
    while (end > start) {
        val point = word.codePointBefore(end)
        if (isWordPoint(point)) break
        end -= Character.charCount(point)
    }
    return word.substring(start, end)
}

/** A selection that can be looked up. */
data class LookupQuery(
    val words: List<Word>,
) {
    val key: String get() = words.joinToString(" ") { it.key }
    val shown: String get() = words.joinToString(" ") { it.shown }

    companion object {
        /** Null when the selection has no words, or is too long to be looked up (it can still be translated). */
        fun parse(text: String): LookupQuery? {
            if (text.codePointCount(0, text.length) > MAX_QUERY_CHARS) return null
            val words = words(text)
            return if (words.isEmpty() || words.size > MAX_QUERY_WORDS) null else LookupQuery(words)
        }
    }
}
