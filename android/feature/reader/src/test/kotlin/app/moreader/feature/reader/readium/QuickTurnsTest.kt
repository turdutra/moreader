package app.moreader.feature.reader.readium

import android.content.Context
import android.provider.Settings
import androidx.test.core.app.ApplicationProvider
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.mozilla.javascript.Scriptable
import org.readium.r2.navigator.OverflowableNavigator
import org.robolectric.RobolectricTestRunner
import java.lang.reflect.Proxy
import org.mozilla.javascript.Context as Script

/** A turn by tap slides for a shorter time than Readium's, and is otherwise Readium's turn (ADR 0035). */
@RunWith(RobolectricTestRunner::class)
class QuickTurnsTest {
    private val context: Context = ApplicationProvider.getApplicationContext()
    private lateinit var script: Script
    private lateinit var page: Scriptable

    /** A page of [PAGES] columns, 100 px each, with functions that jump like Readium's, and a clock that is moved by hand. */
    @Before fun setUp() {
        script = Script.enter()
        script.isInterpretedMode = true
        script.languageVersion = Script.VERSION_ES6
        page = script.initSafeStandardObjects()
        run(
            """
            var window = this, clock = 0, next = 1, frames = {}, trace = [];
            var document = { scrollingElement: { x: 0, get scrollLeft() { return this.x; }, set scrollLeft(v) { this.x = v; trace.push(v); } } };
            var performance = { now: function () { return clock; } };
            function requestAnimationFrame(f) { frames[next] = f; return next++; }
            function cancelAnimationFrame(id) { delete frames[id]; }
            function pass(ms) {
              for (var end = clock + ms; clock < end; ) {
                clock += 10;
                var due = frames; frames = {};
                for (var id in due) due[id](clock);
              }
            }
            function jump(by) {
              return function (animated) {
                if (animated) throw "Readium's own slide";
                var page = document.scrollingElement, to = Math.min(Math.max(page.scrollLeft + by, 0), ${(PAGES - 1) * 100});
                var turned = to !== page.scrollLeft;
                page.scrollLeft = to;
                return turned;
              };
            }
            function go(name) {
              return function (to) { this.said = name; document.scrollingElement.scrollLeft = to; return true; };
            }
            var readium = { scrollRight: jump(100), scrollLeft: jump(-100) };
            ${QuickTurns.JUMPS.joinToString("\n") { """readium.$it = go("$it");""" }}
            """.trimIndent(),
        )
        run(QuickTurns.SCRIPT)
        run(QuickTurns.SCRIPT) // before every turn, and it counts once
    }

    @After fun tearDown() = Script.exit()

    private fun run(source: String): Any? = script.evaluateString(page, source, "test", 1, null)

    private fun x() = Script.toNumber(run("document.scrollingElement.scrollLeft")).toInt()

    @Test fun `a turn slides to the next page and is there in less than 200 ms`() {
        assertEquals(true, run("readium.scrollRight(true)"))
        assertEquals("it begins where the page is", 0, x())
        run("pass(90)")
        assertTrue("on the way: ${x()}", x() in 1..99)
        run("pass(100)")
        assertEquals(100, x())
        run("readium.scrollLeft(true); pass(190)")
        assertEquals(0, x())
    }

    @Test fun `quick taps lose no page and skip none`() {
        run("for (var i = 0; i < 5; i++) { readium.scrollRight(true); pass(30); } pass(200)")
        assertEquals(500, x())
        run("readium.scrollRight(true); pass(50); readium.scrollLeft(true); pass(20); readium.scrollLeft(true); pass(200)")
        assertEquals("forth, back, back", 400, x())
        assertEquals("nothing moves afterwards", 400, x().also { run("pass(500)") })
        assertEquals(400, x())
    }

    @Test fun `the page never goes the wrong way`() {
        run("readium.scrollRight(true); pass(50); trace = []; readium.scrollRight(true); pass(300)")
        // What is set and taken back within one call is never drawn: from the first frame on.
        val drawn = Script.toString(run("trace.slice(3).join()")).split(",").map { it.toDouble() }
        assertEquals("$drawn", drawn.sorted(), drawn)
        assertEquals(200, x())
    }

    @Test fun `the end of a chapter is told, also in the middle of a slide`() {
        run("document.scrollingElement.scrollLeft = ${(PAGES - 2) * 100}")
        assertEquals(true, run("readium.scrollRight(true)"))
        run("pass(30)")
        assertEquals("then Readium goes to the next chapter", false, run("readium.scrollRight(true)"))
        run("pass(300)")
        assertEquals((PAGES - 1) * 100, x())
    }

    @Test fun `a turn without animation is there at once`() {
        run("readium.scrollRight(true); pass(20)")
        assertEquals(true, run("readium.scrollRight(false)"))
        assertEquals(200, x())
        run("pass(300)")
        assertEquals(200, x())
    }

    @Test fun `a jump during a slide stays where it went`() {
        for (name in QuickTurns.JUMPS) {
            run("document.scrollingElement.scrollLeft = 0; readium.scrollRight(true); pass(60)")
            assertEquals("Readium's answer is passed on", true, run("readium.$name(500)"))
            assertEquals(name, run("readium.said").toString())
            run("pass(300)")
            assertEquals(name, 500, x())
            run("readium.scrollRight(true); pass(300)")
            assertEquals("and the next turn goes on from there", 600, x())
        }
    }

    @Test fun `a page without Readium's functions is left alone`() {
        run("readium = { scrollRight: 1 }")
        run(QuickTurns.SCRIPT)
        run("readium = undefined; window.readium = undefined")
        run(QuickTurns.SCRIPT)
    }

    @Test fun `Readium still has the functions this is put around`() {
        val theirs = context.assets
            .open("readium/scripts/readium-reflowable.js")
            .bufferedReader()
            .readText()
        for (name in QuickTurns.FUNCTIONS + QuickTurns.JUMPS) assertTrue(name, "$name:function(" in theirs)
        assertTrue("its slide takes 300 ms; if not, is ours still needed?", "/300,1)" in theirs)
    }

    @Test fun `where the phone removes animations a page is there without one`() {
        val turns = mutableListOf<String>()
        val navigator =
            Proxy.newProxyInstance(javaClass.classLoader, arrayOf(OverflowableNavigator::class.java)) { _, method, args ->
                turns += "${method.name} ${args[0]}"
                true
            } as OverflowableNavigator
        val pages = PageTurns(navigator, context) { turns += "prepared" }
        pages.next()
        pages.previous()
        Settings.Global.putFloat(context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 0f)
        pages.next()
        pages.previous()
        assertEquals(
            listOf("prepared", "goForward true", "prepared", "goBackward true", "goForward false", "goBackward false"),
            turns,
        )
    }

    private companion object {
        const val PAGES = 9
    }
}
