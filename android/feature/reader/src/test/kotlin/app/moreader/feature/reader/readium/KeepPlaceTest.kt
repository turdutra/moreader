package app.moreader.feature.reader.readium

import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Test
import org.mozilla.javascript.Scriptable
import org.mozilla.javascript.Context as Script

/** The words stay on the page when it is laid out anew. Tried in a browser with Readium's own script; this holds the rules. */
class KeepPlaceTest {
    private lateinit var script: Script
    private lateinit var page: Scriptable

    /**
     * A chapter of 10,000 letters on pages 100 px wide, `per` letters on each. What is laid out anew keeps its pixels, as in
     * Readium. Time is moved by hand; `settled()` is what the browser says when the size of the chapter is another.
     */
    @Before fun setUp() {
        script = Script.enter()
        script.isInterpretedMode = true
        script.languageVersion = Script.VERSION_ES6
        page = script.initSafeStandardObjects()
        run(
            """
            var window = this, innerWidth = 100, innerHeight = 600, devicePixelRatio = 1, per = 50, clock = 0, next = 1, due = {};
            var heard = {}, settled = function () {}, text = { nodeType: 3, length: 10000 };
            function setTimeout(f, ms) { due[next] = { f: f, at: clock + ms }; return next++; }
            function clearTimeout(id) { delete due[id]; }
            function requestAnimationFrame(f) { return setTimeout(f, 16); }
            function pass(ms) {
              for (var end = clock + ms; clock < end; clock += 4) {
                for (var id in due) if (due[id].at <= clock) { var f = due[id].f; delete due[id]; f(); }
              }
            }
            function getComputedStyle() { return { writingMode: "horizontal-tb" }; }
            function ResizeObserver(f) { settled = f; this.observe = function () {}; }
            function on(name, f) { heard[name] = f; }
            var document = {
              body: { dir: "" },
              documentElement: { style: { getPropertyValue: function () { return ""; } } },
              fonts: { addEventListener: on },
              addEventListener: on,
              scrollingElement: {
                x: 0, scrollHeight: 600,
                get scrollWidth() { return Math.ceil(text.length / per) * 100; },
                get scrollLeft() { return this.x; },
                set scrollLeft(v) { this.x = v; if (heard.scroll) heard.scroll(); },
              },
              caretRangeFromPoint: function () { return { startContainer: text, startOffset: first() }; },
              createRange: function () {
                return {
                  setStart: function (node, at) { this.at = at; },
                  setEnd: function () {},
                  getClientRects: function () {
                    var left = Math.floor(this.at / per) * 100 - document.scrollingElement.x;
                    return [{ left: left, right: left + 2, top: 10, bottom: 20 }];
                  },
                };
              },
            };
            function first() { return (document.scrollingElement.x / 100) * per; }
            function shows(letter) { return first() <= letter && letter < first() + per; }
            function by(px) { return function () { document.scrollingElement.scrollLeft += px; return true; }; }
            var readium = {
              setCSSProperties: function (to) { per = to; },
              scrollToPosition: function (part) {
                document.scrollingElement.scrollLeft = Math.round((part * document.scrollingElement.scrollWidth) / 100) * 100;
              },
              scrollRight: by(100), scrollLeft: by(-100),
            };
            """.trimIndent(),
        )
        run("readium.scrollToPosition(0.5)")
        run(KeepPlace.SCRIPT)
        run(KeepPlace.SCRIPT) // before every turn and change, and it counts once
    }

    @After fun tearDown() = Script.exit()

    private fun run(source: String): Any? = script.evaluateString(page, source, "test", 1, null)

    private fun first() = Script.toNumber(run("first()")).toInt()

    private fun assertShows(letter: Int) = assertEquals("letter $letter, the page begins at ${first()}", true, run("shows($letter)"))

    @Test fun `a larger type keeps the words, and several changes do not add up`() {
        val letter = first()
        assertEquals(5_000, letter)
        for (per in listOf(20, 33, 70, 45, 50)) {
            run("readium.setCSSProperties($per); pass(200)")
            assertShows(letter)
        }
        assertEquals("as it was", letter, first())
    }

    @Test fun `a font that comes after the text moves nothing`() {
        run("per = 21; settled(); pass(200)")
        assertShows(5_000)
        run("per = 64; heard.loadingdone(); pass(200)")
        assertShows(5_000)
    }

    @Test fun `after a turn the words of the new page are kept`() {
        run("readium.scrollRight(); readium.scrollRight(); pass(300)")
        val letter = first()
        assertEquals(5_100, letter)
        run("readium.setCSSProperties(20); pass(200)")
        assertShows(letter)
    }

    @Test fun `a turn right behind a change goes on from the same words`() {
        run("readium.setCSSProperties(20); readium.scrollRight(); pass(300)")
        assertEquals(5_020, first())
    }

    @Test fun `a change right behind a turn keeps the words of the new page`() {
        run("readium.scrollRight(); readium.setCSSProperties(20); pass(300)")
        assertShows(5_050)
    }

    @Test fun `a page without the functions it knows is left alone`() {
        run("readium = { scrollRight: by(100) }; ${KeepPlace.SCRIPT}")
        assertEquals(false, run("'keepPlace' in readium"))
    }
}
