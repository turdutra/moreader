package app.moreader.data.instep

import app.moreader.data.api.SentenceChapterDto
import app.moreader.data.api.SentenceDto
import app.moreader.feature.reader.VoiceSentence

/** Two sentences this many characters apart are neighbours in the file: a space, a quotation mark. */
private const val NEIGHBOUR_GAP = 4

/** A pause of the narrator up to this long keeps the last sentence marked; a longer one is something else. */
private const val HOLD_S = 3.0

/** A sentence shorter than this with nothing beside it to tell it by could be marked in the wrong place. */
private const val SURE_CHARS = 16

/** The layout's place in a file and the characters' differ a little: this much is the same place. */
private const val SAME_PLACE = 0.002

/** One sentence: when it is spoken and where it is. */
data class Spoken(
    val chapter: Int,
    val start: Double,
    val end: Double,
    val sentence: VoiceSentence,
)

fun SentenceChapterDto.spoken(): List<Spoken> =
    sentences.mapIndexed { i, s ->
        val before = sentences.getOrNull(i - 1)?.takeIf { s.offset - (it.offset + it.length) in 0..NEIGHBOUR_GAP }
        val after = sentences.getOrNull(i + 1)?.takeIf { it.offset - (s.offset + s.length) in 0..NEIGHBOUR_GAP }
        Spoken(chapter, s.start, s.end, voiceSentence(href, length, s, before, after))
    }

private fun voiceSentence(
    href: String,
    length: Int,
    s: SentenceDto,
    before: SentenceDto?,
    after: SentenceDto?,
) = VoiceSentence(
    start = s.start,
    end = s.end,
    href = href,
    progression = if (length > 0) (s.offset.toDouble() / length).coerceIn(0.0, 1.0) else 0.0,
    text = s.text,
    before = before?.text?.let { "$it " }.orEmpty(),
    after = after?.text?.let { " $it" }.orEmpty(),
)

/** Whether [this] sentence can be marked without the risk of marking another like it. One without words is nowhere. */
fun VoiceSentence.isSure(): Boolean = text.isNotBlank() && (text.length >= SURE_CHARS || before.isNotEmpty() || after.isNotEmpty())

/** The sentence spoken at [seconds] of a list in the order of its starts; null before, after, and in what has none. */
fun List<Spoken>.at(seconds: Double): Spoken? {
    val last = getOrNull(firstAfter(seconds) - 1) ?: return null
    return last.takeIf { seconds < it.end + HOLD_S }
}

/** When the next sentence after [seconds] starts; null when there is none. */
fun List<Spoken>.startAfter(seconds: Double): Double? = getOrNull(firstAfter(seconds))?.start

/** Never "found": the place is where the first sentence that starts later would be. */
private fun List<Spoken>.firstAfter(seconds: Double) = -binarySearch { if (it.start <= seconds) -1 else 1 } - 1

/** The first sentence of these that starts at [progression] of its file or later. */
fun List<Spoken>.firstFrom(progression: Double): Spoken? = firstOrNull { it.sentence.progression >= progression - SAME_PLACE }

private fun String.collapsed() = replace(Regex("\\s+"), " ")

private fun commonSuffix(
    a: String,
    b: String,
): Int {
    var n = 0
    while (n < a.length && n < b.length && a[a.length - 1 - n] == b[b.length - 1 - n]) n++
    return n
}

/**
 * The sentence with the selected words: by what stands around them, and of equals the one nearest [progression]. Null
 * when no sentence has them.
 */
fun List<Spoken>.holding(
    selected: String,
    before: String,
    after: String,
    progression: Double,
): Spoken? {
    val words = selected.collapsed().trim()
    if (words.isEmpty()) return null
    val lead = before.collapsed().trimEnd()
    val tail = after.collapsed().trimStart()
    var best: Spoken? = null
    var bestScore = -1
    var bestAway = Double.MAX_VALUE
    forEach { spoken ->
        val s = spoken.sentence
        val around = s.before + s.text + s.after
        var at = s.text.indexOf(words)
        while (at >= 0) {
            val from = s.before.length + at
            val score =
                commonSuffix(around.substring(0, from).trimEnd(), lead) +
                    around
                        .substring(from + words.length)
                        .trimStart()
                        .commonPrefixWith(tail)
                        .length
            val away = kotlin.math.abs(s.progression - progression)
            if (score > bestScore || (score == bestScore && away < bestAway)) {
                best = spoken
                bestScore = score
                bestAway = away
            }
            at = s.text.indexOf(words, at + 1)
        }
    }
    return best
}
