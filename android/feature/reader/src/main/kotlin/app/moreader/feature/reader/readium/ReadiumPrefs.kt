@file:OptIn(ExperimentalReadiumApi::class)

package app.moreader.feature.reader.readium

import app.moreader.feature.reader.OwnFont
import app.moreader.feature.reader.ReaderPalette
import app.moreader.feature.reader.prefs.PageMargins
import app.moreader.feature.reader.prefs.ReaderFont
import app.moreader.feature.reader.prefs.ReaderPrefs
import app.moreader.feature.reader.prefs.ReaderTheme
import app.moreader.feature.reader.prefs.ReadingFlow
import org.readium.adapter.pdfium.navigator.PdfiumPreferences
import org.readium.r2.navigator.epub.EpubPreferences
import org.readium.r2.navigator.preferences.Axis
import org.readium.r2.navigator.preferences.Color
import org.readium.r2.navigator.preferences.FontFamily
import org.readium.r2.navigator.preferences.TextAlign
import org.readium.r2.navigator.preferences.Theme
import org.readium.r2.shared.ExperimentalReadiumApi

/** [ReaderTheme.Auto] resolved against the system's dark mode. */
internal fun ReaderTheme.resolved(systemDark: Boolean): ReaderTheme =
    if (this == ReaderTheme.Auto) {
        if (systemDark) {
            ReaderTheme.Night
        } else {
            ReaderTheme.Paper
        }
    } else {
        this
    }

/** The factor Readium applies to the horizontal page margins (1.0 is its default). */
internal fun PageMargins.readiumFactor(): Double =
    when (this) {
        PageMargins.Narrow -> 0.5
        PageMargins.Normal -> 1.0
        PageMargins.Wide -> 1.8
    }

/**
 * Our preferences as Readium's. The colours are the brand's reader themes (docs/brand/BRAND.md),
 * set as explicit background and text colours on top of Readium's own light/dark/sepia switch.
 * Line height only exists with the publisher's styles off, as in Readium.
 */
fun ReaderPrefs.toEpubPreferences(
    systemDark: Boolean,
    /** Which of the user's own fonts are here. */
    ownFonts: List<OwnFont> = emptyList(),
): EpubPreferences {
    // Readium applies justification and hyphenation only with the book's own styles off.
    val justify = justified && !publisherStyles
    val own = ownFonts.firstOrNull { it.id == ownFont }
    val p = normalized()
    val theme = p.theme.resolved(systemDark)
    val colors = ReaderPalette.of(theme, systemDark)
    return EpubPreferences(
        theme =
            when (theme) {
                ReaderTheme.Night -> Theme.DARK
                ReaderTheme.Sepia -> Theme.SEPIA
                else -> Theme.LIGHT
            },
        backgroundColor = Color(colors.background),
        textColor = Color(colors.text),
        fontSize = p.fontPercent / 100.0,
        fontFamily =
            if (own != null) {
                FontFamily(own.family)
            } else {
                when (p.font) {
                    ReaderFont.Publisher -> null
                    ReaderFont.Serif -> FontFamily.SERIF
                    ReaderFont.SansSerif -> FontFamily.SANS_SERIF
                    ReaderFont.Dyslexic -> FontFamily.OPEN_DYSLEXIC
                }
            },
        textAlign = if (justify) TextAlign.JUSTIFY else null,
        hyphens = if (justify) true else null,
        lineHeight = if (p.publisherStyles) null else p.lineHeight.coerceIn(1.0, 2.0),
        pageMargins = p.margins.readiumFactor(),
        publisherStyles = p.publisherStyles,
        scroll = p.flow == ReadingFlow.Scrolled,
    )
}

/** A PDF page is white paper in every theme; only the way it scrolls and fits follows the settings. */
fun ReaderPrefs.toPdfPreferences(): PdfiumPreferences {
    val scrolled = flow == ReadingFlow.Scrolled
    return PdfiumPreferences(
        scroll = scrolled,
        scrollAxis = if (scrolled) Axis.VERTICAL else Axis.HORIZONTAL,
        fit = if (scrolled) org.readium.r2.navigator.preferences.Fit.WIDTH else org.readium.r2.navigator.preferences.Fit.CONTAIN,
    )
}
