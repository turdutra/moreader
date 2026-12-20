package app.moreader.ui.theme

import androidx.compose.material3.ColorScheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.ui.graphics.Color

/*
 * Every colour of the app is defined in this file. docs/brand/BRAND.md (the brand guide) is
 * written in parallel: when it lands, swap the tokens here and nothing else changes.
 */

// Brand
val Raspberry = Color(0xFFD6034D)
val Ivory = Color(0xFFFEF8EF)
val Blush = Color(0xFFF6A0B5)

// Warm neutrals
private val Ink = Color(0xFF2A1D20)
private val InkMuted = Color(0xFF65545A)
private val Cream = Color(0xFFF8EEE2)
private val CreamDim = Color(0xFFF0E3D6)
private val Outline = Color(0xFF8A767C)
private val OutlineSoft = Color(0xFFDCCBC4)
private val RaspberryDeep = Color(0xFF8E0034)
private val BlushSoft = Color(0xFFFFD9E1)
private val Night = Color(0xFF1B1416)
private val NightRaised = Color(0xFF261C1F)
private val NightHigh = Color(0xFF32262A)
private val ErrorRed = Color(0xFFBA1A1A)

val MoreaderLightColors: ColorScheme =
    lightColorScheme(
        primary = Raspberry,
        onPrimary = Color.White,
        primaryContainer = BlushSoft,
        onPrimaryContainer = Color(0xFF3F0017),
        secondary = RaspberryDeep,
        onSecondary = Color.White,
        secondaryContainer = Cream,
        onSecondaryContainer = Ink,
        tertiary = InkMuted,
        onTertiary = Color.White,
        background = Ivory,
        onBackground = Ink,
        surface = Ivory,
        onSurface = Ink,
        surfaceVariant = CreamDim,
        onSurfaceVariant = InkMuted,
        surfaceContainerLowest = Color.White,
        surfaceContainerLow = Color(0xFFFBF2E6),
        surfaceContainer = Cream,
        surfaceContainerHigh = CreamDim,
        surfaceContainerHighest = Color(0xFFE9DACD),
        outline = Outline,
        outlineVariant = OutlineSoft,
        error = ErrorRed,
        onError = Color.White,
    )

val MoreaderDarkColors: ColorScheme =
    darkColorScheme(
        primary = Blush,
        onPrimary = Color(0xFF5C0023),
        primaryContainer = Color(0xFF8E0034),
        onPrimaryContainer = BlushSoft,
        secondary = Color(0xFFFFB1C4),
        onSecondary = Color(0xFF5C0023),
        secondaryContainer = NightHigh,
        onSecondaryContainer = Color(0xFFF0DDE0),
        tertiary = Color(0xFFCDBAC0),
        onTertiary = Color(0xFF352A2E),
        background = Night,
        onBackground = Color(0xFFEFE0E3),
        surface = Night,
        onSurface = Color(0xFFEFE0E3),
        surfaceVariant = NightHigh,
        onSurfaceVariant = Color(0xFFCDBAC0),
        surfaceContainerLowest = Color(0xFF150F11),
        surfaceContainerLow = Color(0xFF21181B),
        surfaceContainer = NightRaised,
        surfaceContainerHigh = NightHigh,
        surfaceContainerHighest = Color(0xFF3D3034),
        outline = Color(0xFF9E8A90),
        outlineVariant = Color(0xFF4F4044),
        error = Color(0xFFFFB4AB),
        onError = Color(0xFF690005),
    )
