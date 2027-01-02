package app.moreader.feature.reader

import kotlin.math.roundToInt

/** What is on screen, for timing what is read and for the time left (ADR 0039, slice 3). */
data class ReaderPage(
    /** The same key again is the same page. */
    val key: String,
    /** Words on it, null where the text is not at hand (a PDF). */
    val words: Int?,
    /** Scroll mode: the part of the book on screen. */
    val window: ClosedFloatingPointRange<Double>? = null,
    /** The page before was left by turning it, not by a jump or a change of layout. */
    val turned: Boolean = false,
    /** Screens (pages of a PDF) left after this one, null where unknown. */
    val chapterLeft: Int? = null,
    val bookLeft: Int? = null,
)

/**
 * One screen of an ebook in parts of the whole book, 0 to 1. The engines give its share of its chapter (the spine
 * file); the book's share is that times the chapter's. The same rules as `web/src/lib/reading/screens.ts`.
 */
internal data class Screen(
    val from: Double,
    val to: Double,
    val chapterEnd: Double,
    /** The chapter is more than this one screen: `to - from` is the size of a full screen. */
    val full: Boolean,
) {
    /**
     * Screens left in the chapter and the book after this one. [typical] is the last full screen's share of the book: a
     * chapter of one screen says nothing about how much a screen holds.
     */
    fun left(typical: Double?): Pair<Int?, Int?> {
        val share = (if (full) to - from else typical)?.takeIf { it > 0 } ?: return null to null
        return ((chapterEnd - to) / share).roundToInt().coerceAtLeast(0) to ((1 - to) / share).roundToInt().coerceAtLeast(0)
    }

    companion object {
        /** [at]: where in the chapter the screen starts; [size]: its share of the chapter. */
        fun of(
            start: Double,
            end: Double,
            at: Double?,
            size: Double?,
        ): Screen? {
            val span = end - start
            if (at == null || size == null || size <= 0 || span <= 0) return null
            val from = start + at.coerceIn(0.0, 1.0) * span
            return Screen(from, minOf(end, from + size * span), end, full = size < 0.99)
        }
    }
}
