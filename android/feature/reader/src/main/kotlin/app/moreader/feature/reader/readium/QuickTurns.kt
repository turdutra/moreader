package app.moreader.feature.reader.readium

import android.content.Context
import android.provider.Settings
import org.readium.r2.navigator.OverflowableNavigator

/** Turns the pages by a tap, a key or a button: with a slide, or without one where the phone "removes animations". */
internal class PageTurns(
    private val navigator: OverflowableNavigator,
    private val context: Context,
    /** Called before a turn that slides. */
    private val prepare: () -> Unit = {},
) {
    fun next() = turn(navigator::goForward)

    fun previous() = turn(navigator::goBackward)

    private fun turn(go: (animated: Boolean) -> Boolean) {
        val slides = Settings.Global.getFloat(context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) != 0f
        if (slides) prepare()
        go(slides)
    }
}

/**
 * Readium turns a page of an EPUB with a slide of 300 ms, a number inside its script. This puts a slide of [SLIDE_MS] around
 * the same two functions: they still work out where the next page is, whether there is one, and jump there; only the way
 * from here to there is ours. A turn that begins during a slide starts from where that one was going, so quick taps lose no
 * page. Without those functions (another version of Readium) nothing changes. Swipes do not come through here.
 *
 * Readium ends its own slide when it jumps somewhere (a link, a search result, the sentence that is read aloud); it does not
 * know of this one, so [JUMPS] end it: the page that was jumped to must not slide away again.
 *
 * Runs in the page before each turn, and does its work once per page.
 */
internal object QuickTurns {
    /** With the few milliseconds the page takes to hear of the tap: about 200, as in a comic. */
    const val SLIDE_MS = 180

    /** What Readium calls to turn a page. */
    val FUNCTIONS = listOf("scrollLeft", "scrollRight")

    /** What Readium calls to go to a place in the chapter. */
    val JUMPS = listOf("scrollToId", "scrollToLocator", "scrollToPosition", "scrollToStart", "scrollToEnd")

    val SCRIPT =
        """
        (function () {
          var readium = window.readium;
          if (!readium || readium.quickTurns) return;
          if (typeof readium.scrollLeft !== "function" || typeof readium.scrollRight !== "function") return;
          readium.quickTurns = true;
          var frame = null;
          var target = null;
          function stop() {
            cancelAnimationFrame(frame);
            target = null;
          }
          function quick(turn) {
            return function (animated) {
              var page = document.scrollingElement;
              var from = page.scrollLeft;
              if (target !== null) {
                page.scrollLeft = target;
                stop();
              }
              var turned = turn.call(readium, false);
              var to = page.scrollLeft;
              if (!animated || to === from) return turned;
              page.scrollLeft = from;
              target = to;
              var began = performance.now();
              function step(now) {
                var part = Math.min(Math.max(now - began, 0) / $SLIDE_MS, 1);
                if (part < 1) {
                  page.scrollLeft = Math.round(from + (to - from) * (1 - Math.pow(1 - part, 3)));
                  frame = requestAnimationFrame(step);
                } else {
                  page.scrollLeft = to;
                  target = null;
                }
              }
              frame = requestAnimationFrame(step);
              return turned;
            };
          }
          readium.scrollLeft = quick(readium.scrollLeft);
          readium.scrollRight = quick(readium.scrollRight);
          ${JUMPS.joinToString(",", "[", "]") { "\"$it\"" }}.forEach(function (name) {
            var jump = readium[name];
            if (typeof jump !== "function") return;
            readium[name] = function () {
              stop();
              return jump.apply(readium, arguments);
            };
          });
        })();
        """.trimIndent()
}
