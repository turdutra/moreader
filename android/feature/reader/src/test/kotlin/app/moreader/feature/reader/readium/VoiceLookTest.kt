package app.moreader.feature.reader.readium

import app.moreader.feature.reader.VoiceSentence
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.mozilla.javascript.Scriptable
import org.robolectric.RobolectricTestRunner
import org.mozilla.javascript.Context as Script

/** The script that says which of a sentence's characters are on screen. */
@RunWith(RobolectricTestRunner::class)
class VoiceLookTest {
    private lateinit var script: Script
    private lateinit var page: Scriptable

    /**
     * A page 100 px wide with ten characters to a column: a character's place is its number among all of the text's,
     * which the two text nodes of the paragraph number on.
     */
    @Before fun setUp() {
        script = Script.enter()
        script.isInterpretedMode = true
        script.languageVersion = Script.VERSION_ES6
        page = script.initSafeStandardObjects()
        run(
            """
            var window = { innerWidth: 100, innerHeight: 100 }, shift = 0;
            var read = 0;
            function text(data, first) { return { nodeType: 3, get data() { read++; return data; }, first: first }; }
            function element(name, kids) {
              for (var i = 0; i + 1 < kids.length; i++) kids[i].nextSibling = kids[i + 1];
              return { nodeType: 1, nodeName: name, firstChild: kids[0] };
            }
            var one = "Yes. It was a  bright\ncold day. ", two = "Yes. The clocks struck.";
            var document = {
              body: element("body", [element("p", [text(one, 0)]), element("style", [text("p{}", 0)]),
                                     element("p", [text(two, one.length)])]),
              createRange: function () {
                var at;
                return {
                  setStart: function (node, offset) { at = node.first + offset; },
                  setEnd: function () {},
                  getClientRects: function () { return [{ left: Math.floor(at / 10) * 100 - shift, top: 0 }]; }
                };
              }
            };
            """.trimIndent(),
        )
    }

    @After fun tearDown() = Script.exit()

    private fun run(source: String): Any? = script.evaluateString(page, source, "test", 1, null)

    private fun look(
        text: String,
        before: String = "",
        progression: Double = 0.0,
        column: Int = 0,
    ): String {
        run("shift = ${column * 100};")
        return Script.toString(run(VoiceLook.script(VoiceSentence("c.xhtml", progression, text, before = before))))
    }

    @Test fun `the characters of the column on screen, over white space that was collapsed`() {
        // Characters 5 to 29 of the file; the double space counts once.
        val sentence = "It was a bright cold day."
        assertEquals("0 5", look(sentence, column = 0))
        assertEquals("5 14", look(sentence, column = 1))
        assertEquals("0 0", look(sentence, column = 9))
        assertEquals("", look("It was a dark day."))
    }

    @Test fun `of two alike the words before decide, else the place in the chapter`() {
        assertEquals("0 4", look("Yes.", column = 0))
        assertEquals("0 0", look("Yes.", before = "cold day. ", column = 0))
        assertEquals("0 0", look("Yes.", progression = 0.6, column = 0))
        assertEquals("0 4", look("Yes.", before = "cold day. ", column = 3))
    }

    @Test fun `the chapter is read for the first sentence only`() {
        assertEquals("0 4", look("Yes.", column = 0))
        run("read = 0;")
        // In the second paragraph: nothing but that one is looked at again, and no more often than the sentence needs.
        assertEquals("0 0", look("The clocks struck.", column = 9))
        val length = "Yes. The clocks struck.".length
        assertTrue("${run("read")} reads", Script.toNumber(run("read")) <= 2 * length + 2)
        run("read = 0;")
        assertEquals("", look("Words of no chapter."))
        assertEquals("nothing of it", 0, Script.toNumber(run("read")).toInt())
    }

    @Test fun `the words of a chapter are counted at its first screen only`() {
        run(
            """
            var counted = 0;
            document.scrollingElement = { scrollWidth: 400 };
            document.body = { get textContent() { counted++; return " four words\n are here "; } };
            """.trimIndent(),
        )
        repeat(3) { assertEquals("0.25 4", Script.toString(run(PAGED_SCREEN))) }
        assertEquals(1, Script.toNumber(run("counted")).toInt())
    }

    @Test fun `no words are nowhere, and looking for them ends`() {
        assertEquals("", look("", before = "cold day. "))
    }
}
