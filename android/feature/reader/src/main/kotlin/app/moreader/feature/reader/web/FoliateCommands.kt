package app.moreader.feature.reader.web

import app.moreader.feature.reader.FileHint
import app.moreader.feature.reader.OwnFont
import app.moreader.feature.reader.ReaderPalette
import app.moreader.feature.reader.locator.BookPosition
import app.moreader.feature.reader.locator.RestoreTarget
import app.moreader.feature.reader.locator.restoreTarget
import app.moreader.feature.reader.marks.ReaderMark
import app.moreader.feature.reader.prefs.PageMargins
import app.moreader.feature.reader.prefs.ReaderFont
import app.moreader.feature.reader.prefs.ReaderPrefs
import app.moreader.feature.reader.prefs.ReadingFlow
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.add
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

/**
 * The commands the app sends to the reader page (`assets/reader/reader.js`). Each is one
 * `moreader.<name>(<json>)` call run with `evaluateJavascript` on the main frame, and the argument is
 * always JSON built here, never a string pasted from the book.
 */
object FoliateCommands {
    fun open(
        bookPath: String,
        hint: FileHint,
        start: BookPosition?,
        prefs: ReaderPrefs,
        systemDark: Boolean,
        unsafeNote: String? = null,
        ownFonts: List<OwnFont> = emptyList(),
    ): String =
        call(
            "open",
            buildJsonObject {
                put("url", bookPath)
                put("fileName", hint.name)
                put("mimeType", hint.mimeType)
                put("restore", restoreJson(start?.restoreTarget(useCfi = true)))
                put("settings", settings(prefs, systemDark, ownFonts))
                // What the page shows for a chapter it cannot clean, in the app's language.
                if (unsafeNote != null) put("unsafeNote", unsafeNote)
            },
        )

    fun apply(
        prefs: ReaderPrefs,
        systemDark: Boolean,
        ownFonts: List<OwnFont> = emptyList(),
    ): String = call("apply", settings(prefs, systemDark, ownFonts))

    fun next() = call("next", JsonNull)

    fun prev() = call("prev", JsonNull)

    fun goToHref(href: String) = call("goToHref", JsonPrimitive(href))

    fun goToFraction(fraction: Double) = call("goToFraction", JsonPrimitive(fraction.coerceIn(0.0, 1.0)))

    /** Jump to a position (another device's, or one picked in the slider). */
    fun goToPosition(position: BookPosition) = call("restore", restoreJson(position.restoreTarget(useCfi = true)))

    // ---- reader 2 (ADR 0020) ----

    /** The highlights to draw. Each carries its CFI, or (made by another client) the text to look for. */
    fun setMarks(marks: List<ReaderMark>): String =
        call(
            "setMarks",
            buildJsonArray {
                for (mark in marks.filter { it.highlight }) {
                    val position = mark.position ?: continue
                    add(
                        buildJsonObject {
                            put("id", mark.id)
                            put("color", mark.color.hex)
                            put("href", position.href)
                            position.cfi?.let { put("cfi", it) }
                            position.progression?.let { put("progression", it) }
                            if (position.cfi == null) {
                                put("before", mark.textBefore)
                                put("highlight", mark.quote)
                                put("after", mark.textAfter)
                            }
                        },
                    )
                }
            },
        )

    fun goToCfi(cfi: String) = call("goToCfi", JsonPrimitive(cfi))

    fun clearSelection() = call("clearSelection", JsonNull)

    fun search(
        request: Int,
        query: String,
    ) = call(
        "search",
        buildJsonObject {
            put("request", request)
            put("query", query)
        },
    )

    fun clearSearch() = call("clearSearch", JsonNull)

    /** The sentences of the block at the position (`start`), or of the one after it. */
    fun speakStart(request: Int) = call("ttsStart", JsonPrimitive(request))

    fun speakNext(request: Int) = call("ttsNext", JsonPrimitive(request))

    fun speakPrevious(request: Int) = call("ttsPrevious", JsonPrimitive(request))

    /** Marks the sentence being spoken. */
    fun speakMark(id: String) = call("ttsMark", JsonPrimitive(id))

    fun speakStop() = call("ttsStop", JsonNull)

    private fun call(
        name: String,
        argument: JsonElement,
    ): String = "window.moreader&&window.moreader.$name($argument);"

    private fun restoreJson(target: RestoreTarget?): JsonElement =
        when (target) {
            null -> {
                JsonNull
            }

            is RestoreTarget.Cfi -> {
                buildJsonObject {
                    put("kind", "cfi")
                    put("cfi", target.cfi)
                }
            }

            is RestoreTarget.Chapter -> {
                buildJsonObject {
                    put("kind", "href")
                    put("href", target.href)
                    put("progression", target.progression)
                }
            }

            is RestoreTarget.Fraction -> {
                buildJsonObject {
                    put("kind", "fraction")
                    put("fraction", target.fraction)
                }
            }
        }

    /** The layout and the CSS the page applies to every chapter. */
    fun settings(
        prefs: ReaderPrefs,
        systemDark: Boolean,
        ownFonts: List<OwnFont> = emptyList(),
    ): JsonObject {
        val p = prefs.normalized()
        return buildJsonObject {
            put("flow", if (p.flow == ReadingFlow.Scrolled) "scrolled" else "paginated")
            put("gap", marginGap(p.margins))
            put("maxInline", marginMaxInline(p.margins))
            put("css", chapterCss(p, systemDark, ownFonts))
            put("background", ReaderPalette.of(p.theme, systemDark).backgroundHex())
        }
    }

    /** The column gap (percent of the page width) of each margin choice; the web client's values. */
    fun marginGap(margins: PageMargins): Int =
        when (margins) {
            PageMargins.Narrow -> 3
            PageMargins.Normal -> 7
            PageMargins.Wide -> 12
        }

    /** The widest text column (px); the paginator centres it on wide screens. */
    fun marginMaxInline(margins: PageMargins): Int =
        when (margins) {
            PageMargins.Narrow -> 960
            PageMargins.Normal -> 720
            PageMargins.Wide -> 560
        }

    /**
     * The CSS added to every chapter, as the web client's `epubCss`. `!important` is needed to win over
     * the book's own style sheet; sizes use `rem` so they follow the root size set here. The
     * dyslexia font is not shipped for these formats: it falls back to sans-serif.
     */
    fun chapterCss(
        prefs: ReaderPrefs,
        systemDark: Boolean,
        ownFonts: List<OwnFont> = emptyList(),
    ): String {
        val c = ReaderPalette.of(prefs.theme, systemDark)
        val own = ownFonts.firstOrNull { it.id == prefs.ownFont && OwnFont.isSafe(it) }
        val family =
            if (own != null) {
                "\"${own.family}\", serif"
            } else {
                when (prefs.font) {
                    ReaderFont.Publisher -> null
                    ReaderFont.Serif -> "serif"
                    ReaderFont.SansSerif, ReaderFont.Dyslexic -> "sans-serif"
                }
            }
        // Chapters are `blob:` documents: the address has to be a whole one.
        val face =
            own
                ?.let {
                    "@font-face { font-family: \"${it.family}\"; src: url(\"${BookRequestPolicy.ORIGIN}${BookRequestPolicy.FONT_PREFIX}${it.path}\"); }"
                }.orEmpty()
        // The page says the book's language on chapters that do not, which hyphenation needs.
        val justify =
            if (prefs.justified) {
                "p, li, blockquote, dd { text-align: justify !important; -webkit-hyphens: auto !important; hyphens: auto !important; }"
            } else {
                ""
            }
        val fontRule = family?.let { "body, p, li, dd, dt, blockquote, td, th, pre, div { font-family: $it !important; }" }.orEmpty()
        return """
            @namespace epub "http://www.idpf.org/2007/ops";
            :root {
                color-scheme: ${if (c.dark) "dark" else "light"};
                font-size: ${prefs.fontPercent}% !important;
            }
            html, body {
                background-color: ${c.backgroundHex()} !important;
                color: ${c.textHex()} !important;
            }
            a:link, a:visited { color: ${c.linkHex()} !important; }
            body, p, li, dd, dt, blockquote, td, th, pre {
                font-size: 1rem !important;
            }
            p, li, dd, dt, blockquote, div {
                line-height: ${prefs.lineHeight} !important;
            }
            $fontRule
            $face
            $justify
            img, svg, video { max-width: 100%; }
            pre { white-space: pre-wrap !important; }
            aside[epub|type~="footnote"] { display: none; }
            """.trimIndent()
    }
}
