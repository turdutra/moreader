package app.moreader.ui.theme

import androidx.compose.material3.ColorScheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.ui.graphics.Color

/*
 * Every colour of the app is defined in this file, taken from the brand guide
 * (docs/brand/BRAND.md, values in docs/brand/tokens.json, contrast checked by
 * docs/brand/contrast.py). Change them there first, then here.
 */

// Palette (BRAND.md "Palette")
val Raspberry = Color(0xFFCF034C) // raspberry-600, the logo
private val Raspberry700 = Color(0xFFA80240)
private val Raspberry800 = Color(0xFF82022F)
private val Raspberry900 = Color(0xFF5C0121)
private val Raspberry400 = Color(0xFFFF6A95) // dark-theme accent (the logo fails on dark)
private val Raspberry300 = Color(0xFFFF8FB0)
private val Raspberry100 = Color(0xFFFFDCE6)
val Ivory = Color(0xFFFEF8EF) // ivory-100, the logo's pages
private val Ivory50 = Color(0xFFFFFDFA)
private val Ivory200 = Color(0xFFF8EEE0)
private val Ivory300 = Color(0xFFEBDFD2)
val Blush = Color(0xFFFBA1AA) // blush-300, the logo's page lines
private val Blush100 = Color(0xFFFDDDE0)
private val Ink900 = Color(0xFF211817)
private val Ink600 = Color(0xFF6B5A57)
private val Ink500 = Color(0xFF877673)

// Semantic tokens (BRAND.md "Tokens")
private val DarkBg = Color(0xFF171112)
private val DarkSurface = Color(0xFF211819)
private val DarkRaised = Color(0xFF2C2123)
private val DarkHigh = Color(0xFF382B2E)
private val DarkText = Color(0xFFF6EDE7)
private val DarkMuted = Color(0xFFB9A9AB)
private val DarkBorder = Color(0xFF3A2E31)
private val DarkBorderStrong = Color(0xFF8A7A7D)

val MoreaderLightColors: ColorScheme =
    lightColorScheme(
        primary = Raspberry,
        onPrimary = Color.White,
        primaryContainer = Raspberry100,
        onPrimaryContainer = Raspberry900,
        secondary = Raspberry700,
        onSecondary = Color.White,
        secondaryContainer = Blush100,
        onSecondaryContainer = Raspberry900,
        tertiary = Ink600,
        onTertiary = Color.White,
        background = Ivory,
        onBackground = Ink900,
        surface = Ivory,
        onSurface = Ink900,
        surfaceVariant = Ivory200,
        onSurfaceVariant = Ink600,
        surfaceContainerLowest = Color.White,
        surfaceContainerLow = Ivory50,
        surfaceContainer = Ivory50,
        surfaceContainerHigh = Ivory200,
        surfaceContainerHighest = Ivory300,
        outline = Ink500,
        outlineVariant = Ivory300,
        error = Color(0xFFB42318),
        onError = Color.White,
    )

val MoreaderDarkColors: ColorScheme =
    darkColorScheme(
        primary = Raspberry400,
        onPrimary = Color(0xFF2B0612),
        primaryContainer = Raspberry800,
        onPrimaryContainer = Raspberry100,
        secondary = Raspberry300,
        onSecondary = Color(0xFF2B0612),
        secondaryContainer = DarkHigh,
        onSecondaryContainer = DarkText,
        tertiary = DarkMuted,
        onTertiary = DarkBg,
        background = DarkBg,
        onBackground = DarkText,
        surface = DarkBg,
        onSurface = DarkText,
        surfaceVariant = DarkRaised,
        onSurfaceVariant = DarkMuted,
        surfaceContainerLowest = Color(0xFF120D0C),
        surfaceContainerLow = DarkSurface,
        surfaceContainer = DarkSurface,
        surfaceContainerHigh = DarkRaised,
        surfaceContainerHighest = DarkHigh,
        outline = DarkBorderStrong,
        outlineVariant = DarkBorder,
        error = Color(0xFFFF8A7A),
        onError = Color(0xFF2D0A06),
    )
