@file:OptIn(org.readium.r2.shared.ExperimentalReadiumApi::class)

package app.moreader.feature.reader.readium

import app.moreader.feature.reader.prefs.PageMargins
import app.moreader.feature.reader.prefs.ReaderFont
import app.moreader.feature.reader.prefs.ReaderPrefs
import app.moreader.feature.reader.prefs.ReaderTheme
import app.moreader.feature.reader.prefs.ReadingFlow
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith
import org.readium.r2.navigator.preferences.Axis
import org.readium.r2.navigator.preferences.Color
import org.readium.r2.navigator.preferences.FontFamily
import org.readium.r2.navigator.preferences.Theme
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class ReadiumPrefsTest {
    @Test fun `the brand themes become readium themes with the brand colours`() {
        val paper = ReaderPrefs(theme = ReaderTheme.Paper).toEpubPreferences(systemDark = true)
        assertEquals(Theme.LIGHT, paper.theme)
        assertEquals(Color(0xFFFDFAF4.toInt()), paper.backgroundColor)
        assertEquals(Color(0xFF2A1F1E.toInt()), paper.textColor)
        val sepia = ReaderPrefs(theme = ReaderTheme.Sepia).toEpubPreferences(false)
        assertEquals(Theme.SEPIA, sepia.theme)
        assertEquals(Color(0xFFF4ECD8.toInt()), sepia.backgroundColor)
        val night = ReaderPrefs(theme = ReaderTheme.Night).toEpubPreferences(false)
        assertEquals(Theme.DARK, night.theme)
        assertEquals(Color(0xFF141011.toInt()), night.backgroundColor)
        assertEquals(Color(0xFFDDD3CE.toInt()), night.textColor)
    }

    @Test fun `auto follows the system`() {
        assertEquals(Theme.DARK, ReaderPrefs().toEpubPreferences(systemDark = true).theme)
        assertEquals(Theme.LIGHT, ReaderPrefs().toEpubPreferences(systemDark = false).theme)
    }

    @Test fun `size, font, margins and scrolling`() {
        val p =
            ReaderPrefs(fontPercent = 130, font = ReaderFont.Dyslexic, margins = PageMargins.Wide, flow = ReadingFlow.Scrolled)
                .toEpubPreferences(false)
        assertEquals(1.3, p.fontSize!!, 1e-9)
        assertEquals(FontFamily.OPEN_DYSLEXIC, p.fontFamily)
        assertEquals(1.8, p.pageMargins!!, 0.0)
        assertEquals(true, p.scroll)
        assertEquals(null, ReaderPrefs(font = ReaderFont.Publisher).toEpubPreferences(false).fontFamily)
        assertEquals(FontFamily.SERIF, ReaderPrefs(font = ReaderFont.Serif).toEpubPreferences(false).fontFamily)
        assertEquals(FontFamily.SANS_SERIF, ReaderPrefs(font = ReaderFont.SansSerif).toEpubPreferences(false).fontFamily)
    }

    @Test fun `line height needs the publisher styles off`() {
        assertNull(ReaderPrefs(lineHeight = 1.8, publisherStyles = true).toEpubPreferences(false).lineHeight)
        assertEquals(1.8, ReaderPrefs(lineHeight = 1.8, publisherStyles = false).toEpubPreferences(false).lineHeight!!, 0.0)
        assertEquals(false, ReaderPrefs(publisherStyles = false).toEpubPreferences(false).publisherStyles)
    }

    @Test fun `a pdf scrolls vertically and fits the width, or turns pages and fits the page`() {
        val scrolled = ReaderPrefs(flow = ReadingFlow.Scrolled).toPdfPreferences()
        assertEquals(true, scrolled.scroll)
        assertEquals(Axis.VERTICAL, scrolled.scrollAxis)
        assertEquals(org.readium.r2.navigator.preferences.Fit.WIDTH, scrolled.fit)
        val paged = ReaderPrefs(flow = ReadingFlow.Paginated).toPdfPreferences()
        assertEquals(false, paged.scroll)
        assertEquals(org.readium.r2.navigator.preferences.Fit.CONTAIN, paged.fit)
    }

    @Test fun `justified is hyphenated, and only with the book's own styles off`() {
        val own = ReaderPrefs(justified = true, publisherStyles = false).toEpubPreferences(false)
        assertEquals(org.readium.r2.navigator.preferences.TextAlign.JUSTIFY, own.textAlign)
        assertEquals(true, own.hyphens)
        val books = ReaderPrefs(justified = true, publisherStyles = true).toEpubPreferences(false)
        assertNull(books.textAlign)
        assertNull(books.hyphens)
    }

    @Test fun `a font of one's own is used while it is on the phone`() {
        val prefs = ReaderPrefs(font = ReaderFont.Serif, ownFont = "abc")
        val here = listOf(
            app.moreader.feature.reader
                .OwnFont("abc", "Mine", java.io.File("/x/abc.ttf")),
        )
        assertEquals(FontFamily("moreader-own-abc"), prefs.toEpubPreferences(false, here).fontFamily)
        assertEquals(FontFamily.SERIF, prefs.toEpubPreferences(false).fontFamily)
    }
}
