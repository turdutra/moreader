package app.moreader.feature.reader.prefs

import app.moreader.feature.reader.ReaderPalette
import app.moreader.feature.reader.TestFiles
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertSame
import org.junit.Test

class PaletteTest {
    private val tokens = Json
        .parseToJsonElement(
            TestFiles.repo.resolve("docs/brand/tokens.json").readText(),
        ).jsonObject["reader"]!!
        .jsonObject

    private fun check(
        name: String,
        colors: app.moreader.feature.reader.ReaderColors,
    ) {
        val t = tokens[name]!!.jsonObject
        assertEquals(name, t["background"]!!.jsonPrimitive.content.lowercase(), colors.backgroundHex())
        assertEquals(name, t["text"]!!.jsonPrimitive.content.lowercase(), colors.textHex())
        assertEquals(name, t["link"]!!.jsonPrimitive.content.lowercase(), colors.linkHex())
        assertEquals(name, t["scheme"]!!.jsonPrimitive.content == "dark", colors.dark)
    }

    @Test fun `the reader themes are the brand tokens`() {
        check("paper", ReaderPalette.Paper)
        check("sepia", ReaderPalette.Sepia)
        check("night", ReaderPalette.Night)
    }

    @Test fun `auto follows the system`() {
        assertSame(ReaderPalette.Paper, ReaderPalette.of(ReaderTheme.Auto, systemDark = false))
        assertSame(ReaderPalette.Night, ReaderPalette.of(ReaderTheme.Auto, systemDark = true))
        assertSame(ReaderPalette.Sepia, ReaderPalette.of(ReaderTheme.Sepia, systemDark = true))
    }
}
