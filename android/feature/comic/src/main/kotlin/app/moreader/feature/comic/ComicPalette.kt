package app.moreader.feature.comic

import androidx.compose.material3.ColorScheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Immutable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver

/**
 * The reader's colours per theme (docs/brand/BRAND.md, "Reader themes"): the page background and
 * text of paper, sepia and night, the raspberry accent of the light themes (Raspberry 600, 700 in
 * sepia) and the lighter Raspberry 400 on night. The chrome (bars, panels) sits on a surface a
 * shade apart from the background.
 */
@Immutable
internal class ComicPalette(
    val background: Color,
    val onBackground: Color,
    val chrome: Color,
    val accent: Color,
    val onAccent: Color,
    val outline: Color,
    val dark: Boolean,
) {
    fun colorScheme(): ColorScheme {
        val soft = accent.copy(alpha = 0.18f).compositeOver(chrome)
        return if (dark) {
            darkColorScheme(
                primary = accent,
                onPrimary = onAccent,
                background = background,
                onBackground = onBackground,
                surface = chrome,
                onSurface = onBackground,
                surfaceVariant = outline.copy(alpha = 0.35f).compositeOver(chrome),
                onSurfaceVariant = onBackground,
                outline = outline,
                secondaryContainer = soft,
                onSecondaryContainer = onBackground,
            )
        } else {
            lightColorScheme(
                primary = accent,
                onPrimary = onAccent,
                background = background,
                onBackground = onBackground,
                surface = chrome,
                onSurface = onBackground,
                surfaceVariant = outline.copy(alpha = 0.35f).compositeOver(chrome),
                onSurfaceVariant = onBackground,
                outline = outline,
                secondaryContainer = soft,
                onSecondaryContainer = onBackground,
            )
        }
    }
}

internal fun ReaderTheme.palette(): ComicPalette =
    when (this) {
        ReaderTheme.PAPER ->
            ComicPalette(
                background = Color(0xFFFDFAF4),
                onBackground = Color(0xFF2A1F1E),
                chrome = Color(0xFFFFFDFA),
                accent = Color(0xFFCF034C),
                onAccent = Color(0xFFFFFFFF),
                outline = Color(0xFF877673),
                dark = false,
            )
        ReaderTheme.SEPIA ->
            ComicPalette(
                background = Color(0xFFF4ECD8),
                onBackground = Color(0xFF433422),
                chrome = Color(0xFFFAF4E4),
                accent = Color(0xFF8A1B45),
                onAccent = Color(0xFFFFFFFF),
                outline = Color(0xFF8A7556),
                dark = false,
            )
        ReaderTheme.NIGHT ->
            ComicPalette(
                background = Color(0xFF141011),
                onBackground = Color(0xFFDDD3CE),
                chrome = Color(0xFF211819),
                accent = Color(0xFFFF6A95),
                onAccent = Color(0xFF2B0612),
                outline = Color(0xFF8A7A7D),
                dark = true,
            )
    }
