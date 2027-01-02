package app.moreader.feature.reader.safety

import app.moreader.feature.reader.TestFiles
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * The same sanitizer exists three times: `web/src/lib/reader/sanitize.ts` (web client), the JavaScript
 * port in the WebView reader's page, and [MarkupSanitizer] (Readium's EPUB pages). The rules are lists
 * of names: this fails when one copy gets an entry the others do not have.
 */
class SanitizerParityTest {
    private val ts = TestFiles.repo.resolve("web/src/lib/reader/sanitize.ts").readText()
    private val js = TestFiles.module.resolve("src/main/assets/reader/sanitize.js").readText()

    private fun list(
        source: String,
        name: String,
    ): List<String> {
        val body =
            Regex("""$name\s*=\s*\[(.*?)\]""", RegexOption.DOT_MATCHES_ALL).find(source)?.groupValues?.get(1) ?: error("$name not found")
        return Regex("""'([^']+)'""").findAll(body).map { it.groupValues[1] }.toList()
    }

    private fun check(
        name: String,
        kotlin: List<String>,
    ) {
        val web = list(ts, name).sorted()
        assertEquals("$name: android page vs web", web, list(js, name).sorted())
        assertEquals("$name: kotlin vs web", web, kotlin.sorted())
    }

    @Test fun `forbidden elements`() = check("FORBIDDEN_ELEMENTS", MarkupSanitizer.FORBIDDEN_ELEMENTS)

    @Test fun `forbidden link rels`() = check("FORBIDDEN_LINK_RELS", MarkupSanitizer.FORBIDDEN_LINK_RELS)

    @Test fun `url attributes`() = check("URL_ATTRIBUTES", MarkupSanitizer.URL_ATTRIBUTES)

    @Test fun `forbidden attributes`() = check("FORBIDDEN_ATTRIBUTES", MarkupSanitizer.FORBIDDEN_ATTRIBUTES)

    @Test fun `markup types`() {
        // isMarkupType in both languages names the same four types
        val types = Regex("""'((?:application|text|image)/[a-z+]+)'""")
        val web = types.findAll(ts.substringAfter("export function isMarkupType").substringBefore("}")).map { it.groupValues[1] }.toSet()
        val android = types
            .findAll(
                js.substringAfter("export function isMarkupType").substringBefore("}"),
            ).map { it.groupValues[1] }
            .toSet()
        assertEquals(web, android)
        assertEquals(4, web.size)
        // ... and every page is cleaned that a web view takes for markup, in capitals and with parameters too.
        assertTrue("'text/xml'" in js.substringAfter("export function markupType").substringBefore("\n}"))
        for (type in web + "text/xml" + "Application/XHTML+XML; charset=utf-8") {
            assertNotNull(type, MarkupSanitizer.kindOfMediaType(type))
        }
    }
}
