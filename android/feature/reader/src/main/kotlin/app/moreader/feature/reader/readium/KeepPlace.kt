package app.moreader.feature.reader.readium

/**
 * Keeps the words on the page when the page is laid out anew: a larger type, another font or margins, a font or a picture that
 * arrives after the text, a turned phone. Readium keeps the distance from the beginning of the chapter in pixels, and the same
 * distance holds fewer words in a larger type: a long chapter jumped back by many pages, and that place was saved.
 *
 * The page remembers a letter of its first line whenever it has come to rest, and goes back to the page that has this letter
 * after each change. The letter stays the same one until the reader moves, so several changes in a row do not add up. Turns
 * and jumps are Readium's own and end whatever is being settled.
 *
 * Runs when a chapter is there, before a turn and before the settings change, and does its work once per chapter.
 */
internal object KeepPlace {
    /** What Readium calls to change the look of a chapter. */
    val CHANGES = listOf("setCSSProperties", "setProperty", "removeProperty")

    /** After the last sign of a change: Readium puts the page straight within two frames. */
    const val SETTLE_MS = 60

    /** At rest: nothing has moved for this long. */
    const val REST_MS = 120

    val SCRIPT =
        """
        (function () {
          var readium = window.readium;
          var page = document.scrollingElement;
          if (!readium || readium.keepPlace || !page || typeof readium.scrollToPosition !== "function") return;
          if (!document.caretRangeFromPoint) return;
          readium.keepPlace = true;
          var goTo = readium.scrollToPosition;
          var place = null;
          var top = 0;
          var size = "";
          var settling = false;
          var timer = null;
          var rest = null;
          function measure() {
            return page.scrollWidth + "x" + page.scrollHeight;
          }
          // As Readium measures a page: a pixel lost for each would be a page after some hundred.
          function width() {
            var android = window.Android;
            return android && android.getViewportWidth ? android.getViewportWidth() / window.devicePixelRatio : window.innerWidth;
          }
          function scrolls() {
            var style = document.documentElement.style;
            return ["--USER__view", "--USER__scroll"].some(function (name) {
              return style.getPropertyValue(name).trim() === "readium-scroll-on";
            });
          }
          function letter() {
            var w = window.innerWidth;
            var h = window.innerHeight;
            for (var y = 8; y < h; y += 16) {
              for (var i = 1; i < 4; i++) {
                var at = document.caretRangeFromPoint((w * i) / 4, y);
                var text = at && at.startContainer;
                if (!text || text.nodeType !== 3 || !text.length) continue;
                var from = Math.min(at.startOffset, text.length - 1);
                var range = document.createRange();
                range.setStart(text, from);
                range.setEnd(text, from + 1);
                var box = range.getClientRects()[0];
                if (box && box.right > 0 && box.left < w && box.bottom > 0 && box.top < h) return range;
              }
            }
            return null;
          }
          function remember() {
            place = letter();
            top = place ? place.getClientRects()[0].top : 0;
            size = measure();
          }
          function restore() {
            var box = place && place.getClientRects()[0];
            if (!box) return;
            if (scrolls()) {
              page.scrollTop += box.top - top;
              return;
            }
            // Written from top to bottom: left to Readium.
            if (getComputedStyle(document.documentElement).writingMode.indexOf("vertical") === 0) return;
            var w = width();
            if (box.right > 0 && box.left < w) return;
            var right = document.body.dir.toLowerCase() === "rtl";
            var way = right ? w - (box.right + page.scrollLeft) : box.left + page.scrollLeft;
            var part = (Math.floor((way + 1) / w) * w) / page.scrollWidth;
            goTo.call(readium, Math.min(Math.max(part, 0), 1));
          }
          function settle() {
            restore();
            size = measure();
            // What the page says of its own movement comes with the next frames.
            requestAnimationFrame(function () {
              requestAnimationFrame(function () {
                settling = false;
              });
            });
          }
          function changed() {
            settling = true;
            clearTimeout(timer);
            timer = setTimeout(settle, $SETTLE_MS);
          }
          function moved() {
            place = null;
            clearTimeout(rest);
            rest = setTimeout(function () {
              if (!settling) remember();
            }, $REST_MS);
          }
          document.addEventListener("scroll", function () {
            if (settling) return;
            if (measure() !== size) changed();
            else moved();
          }, { passive: true });
          new ResizeObserver(function () {
            if (measure() !== size) changed();
          }).observe(document.body);
          if (document.fonts) document.fonts.addEventListener("loadingdone", changed);
          ${CHANGES.toScript()}.forEach(function (name) {
            var change = readium[name];
            if (typeof change !== "function") return;
            readium[name] = function () {
              if (!settling && !place) remember();
              var done = change.apply(readium, arguments);
              changed();
              return done;
            };
          });
          ${(QuickTurns.FUNCTIONS + QuickTurns.JUMPS).toScript()}.forEach(function (name) {
            var move = readium[name];
            if (typeof move !== "function") return;
            readium[name] = function () {
              if (settling) {
                // A turn goes on from the words that were there.
                clearTimeout(timer);
                restore();
                size = measure();
                settling = false;
              }
              var done = move.apply(readium, arguments);
              moved();
              return done;
            };
          });
          remember();
        })();
        """.trimIndent()

    private fun List<String>.toScript() = joinToString(",", "[", "]") { "\"$it\"" }
}
