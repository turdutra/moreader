package app.moreader.feature.reader

import app.moreader.feature.reader.prefs.ReaderTheme

/** The colours of one reader theme: `docs/brand/BRAND.md`, "Reader themes" (text at 7:1 or better). */
data class ReaderColors(
    val background: Int,
    val text: Int,
    val link: Int,
    val dark: Boolean,
) {
    fun backgroundHex() = hex(background)

    fun textHex() = hex(text)

    fun linkHex() = hex(link)

    private fun hex(argb: Int) = "#%06x".format(argb and 0xFFFFFF)
}

/** Paper (stored as `light`), sepia and night (`dark`) as in the web client and `tokens.json`. */
object ReaderPalette {
    val Paper = ReaderColors(0xFFFDFAF4.toInt(), 0xFF2A1F1E.toInt(), 0xFFA80240.toInt(), dark = false)
    val Sepia = ReaderColors(0xFFF4ECD8.toInt(), 0xFF433422.toInt(), 0xFF8A1B45.toInt(), dark = false)
    val Night = ReaderColors(0xFF141011.toInt(), 0xFFDDD3CE.toInt(), 0xFFFF8FB0.toInt(), dark = true)

    /** [ReaderTheme.Auto] follows the system's dark mode ([systemDark]). */
    fun of(
        theme: ReaderTheme,
        systemDark: Boolean,
    ): ReaderColors =
        when (theme) {
            ReaderTheme.Paper -> Paper
            ReaderTheme.Sepia -> Sepia
            ReaderTheme.Night -> Night
            ReaderTheme.Auto -> if (systemDark) Night else Paper
        }
}
