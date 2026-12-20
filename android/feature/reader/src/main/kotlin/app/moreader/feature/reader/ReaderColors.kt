package app.moreader.feature.reader

import androidx.compose.material3.ColorScheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver

/**
 * The Material colours of the reader's chrome (bars, sheets, dialogs) for a theme: the page's own
 * background and text, the raspberry accent of the light themes (700 on sepia) and the lighter
 * Raspberry 400 on night, with surfaces a shade apart from the page (docs/brand/BRAND.md).
 */
internal fun chromeColorScheme(colors: ReaderColors): ColorScheme {
    val night = colors.dark
    val sepia = !night && colors.background == ReaderPalette.Sepia.background
    val background = Color(colors.background)
    val text = Color(colors.text)
    val accent =
        when {
            night -> Color(0xFFFF6A95)
            sepia -> Color(0xFF8A1B45)
            else -> Color(0xFFCF034C)
        }
    val onAccent = if (night) Color(0xFF2B0612) else Color.White
    val chrome =
        when {
            night -> Color(0xFF211819)
            sepia -> Color(0xFFFAF4E4)
            else -> Color(0xFFFFFDFA)
        }
    val outline = if (night) {
        Color(0xFF8A7A7D)
    } else if (sepia) {
        Color(0xFF8A7556)
    } else {
        Color(0xFF877673)
    }
    val soft = accent.copy(alpha = 0.18f).compositeOver(chrome)
    val variant = outline.copy(alpha = 0.35f).compositeOver(chrome)
    return if (night) {
        darkColorScheme(
            primary = accent,
            onPrimary = onAccent,
            background = background,
            onBackground = text,
            surface = chrome,
            onSurface = text,
            surfaceVariant = variant,
            onSurfaceVariant = text,
            outline = outline,
            secondaryContainer = soft,
            onSecondaryContainer = text,
            surfaceContainer = chrome,
            surfaceContainerHigh = chrome,
            surfaceContainerLow = chrome,
        )
    } else {
        lightColorScheme(
            primary = accent,
            onPrimary = onAccent,
            background = background,
            onBackground = text,
            surface = chrome,
            onSurface = text,
            surfaceVariant = variant,
            onSurfaceVariant = text,
            outline = outline,
            secondaryContainer = soft,
            onSecondaryContainer = text,
            surfaceContainer = chrome,
            surfaceContainerHigh = chrome,
            surfaceContainerLow = chrome,
        )
    }
}
