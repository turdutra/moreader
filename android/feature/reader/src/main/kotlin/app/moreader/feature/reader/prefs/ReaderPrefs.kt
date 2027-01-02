package app.moreader.feature.reader.prefs

import kotlinx.serialization.Serializable
import kotlin.math.roundToInt

@Serializable
enum class ReaderTheme {
    /** Paper by day, night in the system's dark mode. */
    Auto,
    Paper,
    Sepia,
    Night,
}

@Serializable
enum class ReaderFont {
    /** Whatever the book says. */
    Publisher,
    Serif,
    SansSerif,

    /**
     * OpenDyslexic, shipped with Readium (EPUB only: the WebView reader for MOBI/FB2 has no copy of
     * the font and uses sans-serif instead).
     */
    Dyslexic,
}

@Serializable
enum class PageMargins {
    Narrow,
    Normal,
    Wide,
}

@Serializable
enum class ReadingFlow {
    Paginated,
    Scrolled,
}

/**
 * How the reader looks and behaves. The same settings apply to every book on this device (like the
 * web client's `ReaderSettings`), and are stored by [ReaderPrefsStore]. Always build one with
 * [normalized] when it comes from outside (storage), so a hand-edited value cannot break a reader.
 */
@Serializable
data class ReaderPrefs(
    val theme: ReaderTheme = ReaderTheme.Auto,
    /** Text size in percent of the book's own size. */
    val fontPercent: Int = DEFAULT_FONT_PERCENT,
    val font: ReaderFont = ReaderFont.Publisher,
    /** Line height as a multiple of the font size. Only applies with [publisherStyles] off in EPUB. */
    val lineHeight: Double = DEFAULT_LINE_HEIGHT,
    val margins: PageMargins = PageMargins.Normal,
    val flow: ReadingFlow = ReadingFlow.Paginated,
    /** Keep the book's own styles (fonts, spacing). Off lets line height and the font apply fully. */
    val publisherStyles: Boolean = true,
    /** Justified text, hyphenated by the book's language. In EPUB only with the book's own styles off. */
    val justified: Boolean = false,
    /** A font of the user's own (its id on the server), used instead of [font] while it is on this phone. */
    val ownFont: String? = null,
    /** Volume keys turn pages. Off by default: they are not ours to take. */
    val volumeKeys: Boolean = false,
    val keepScreenOn: Boolean = false,
    /**
     * The new PDF view (text, highlights, search; it scrolls) instead of the simple one, which turns pages, where the
     * phone can run it (ADR 0039, 9). One choice for all PDFs.
     */
    val newPdfView: Boolean = false,
    /** "12 min left", from this phone's reading pace (ADR 0039). One switch for all readers. */
    val showTimeLeft: Boolean = true,
) {
    /** These settings with the typography of [other]: what "Only for this book" keeps with a book. */
    fun withTypography(other: ReaderPrefs): ReaderPrefs =
        copy(
            fontPercent = other.fontPercent,
            font = other.font,
            ownFont = other.ownFont,
            lineHeight = other.lineHeight,
            margins = other.margins,
            publisherStyles = other.publisherStyles,
            justified = other.justified,
        )

    /** The values clamped to what the readers support, snapped to the steps of the sliders. */
    fun normalized(): ReaderPrefs =
        copy(
            fontPercent = snap(
                fontPercent.toDouble(),
                FONT_PERCENT_MIN,
                FONT_PERCENT_MAX,
                FONT_PERCENT_STEP,
                DEFAULT_FONT_PERCENT.toDouble(),
            ).roundToInt(),
            lineHeight = snap(lineHeight, LINE_HEIGHT_MIN, LINE_HEIGHT_MAX, LINE_HEIGHT_STEP, DEFAULT_LINE_HEIGHT),
        )

    companion object {
        const val DEFAULT_FONT_PERCENT = 100
        const val FONT_PERCENT_MIN = 70
        const val FONT_PERCENT_MAX = 220
        const val FONT_PERCENT_STEP = 10
        const val DEFAULT_LINE_HEIGHT = 1.5
        const val LINE_HEIGHT_MIN = 1.2
        const val LINE_HEIGHT_MAX = 2.0
        const val LINE_HEIGHT_STEP = 0.1
    }
}

private fun snap(
    value: Double,
    min: Number,
    max: Number,
    step: Number,
    fallback: Double,
): Double {
    if (!value.isFinite()) return fallback
    val lo = min.toDouble()
    val hi = max.toDouble()
    val st = step.toDouble()
    val clamped = value.coerceIn(lo, hi)
    // Round to the step grid and to two decimals, so 1.2 + 0.1 never becomes 1.3000000000000003.
    return (Math.round(clamped / st - lo / st) * st * 100.0 + lo * 100.0).roundToInt() / 100.0
}
