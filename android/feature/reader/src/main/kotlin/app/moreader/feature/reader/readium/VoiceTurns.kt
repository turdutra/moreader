package app.moreader.feature.reader.readium

import app.moreader.feature.reader.VoiceSentence
import kotlinx.coroutines.delay
import kotlinx.serialization.json.JsonPrimitive

/** Which of a sentence's characters are on the page on screen: from [from] up to, not with, [to]. */
internal data class Seen(
    val from: Int,
    val to: Int,
) {
    fun holds(at: Int) = at in from until to
}

/** The character the voice is at, going evenly through the sentence. */
internal fun spokenChar(
    seconds: Double,
    sentence: VoiceSentence,
): Int {
    val length = sentence.end - sentence.start
    if (length <= 0 || sentence.text.isEmpty()) return 0
    val share = ((seconds - sentence.start) / length).coerceIn(0.0, 1.0)
    return (share * sentence.text.length).toInt().coerceAtMost(sentence.text.length - 1)
}

/** The sentence from its character [at] on: what to go to when that one is on another page. */
internal fun VoiceSentence.restFrom(at: Int): VoiceSentence =
    if (at <= 0 || at >= text.length) {
        this
    } else {
        copy(text = text.substring(at), before = (before + text.substring(0, at)).takeLast(CONTEXT_CHARS))
    }

private const val CONTEXT_CHARS = 64

/** How often the voice is compared with the page. */
private const val LOOK_MS = 200L

/** A page that was gone to, a chapter above all, takes a moment to be there. */
private const val SETTLE_MS = 250L
private const val SETTLES = 4

/** A sentence that ended this long ago is an old one (the reader was away): the next is on its way. */
private const val OLD_S = 5.0

/**
 * Keeps the spoken words of [sentence] on the screen for as long as it is not cancelled: nothing moves while the voice
 * is on the page, and when it passes the break (or was elsewhere to begin with) [goTo] is asked for the page of the
 * character it is at. [look] says what is on screen, null when the sentence is not on it at all. When going does not
 * bring the words there, the page is left alone until the next sentence.
 */
internal suspend fun keepInSight(
    sentence: VoiceSentence,
    now: () -> Double,
    look: suspend () -> Seen?,
    goTo: suspend (at: Int) -> Unit,
) {
    var seen = look()
    while (true) {
        val seconds = now()
        if (seconds > sentence.end + OLD_S) return
        val at = spokenChar(seconds, sentence)
        if (seen?.holds(at) != true) {
            // The page may have changed since it was looked at (type, rotation).
            seen = look()
            if (seen?.holds(at) != true) {
                goTo(at)
                var tries = 0
                do {
                    delay(SETTLE_MS)
                    seen = look()
                } while (seen?.holds(at) != true && ++tries < SETTLES)
                if (seen?.holds(at) != true) return
            }
        }
        delay(LOOK_MS)
    }
}

/** What [VoiceLook.script] answers, or null. */
internal fun seenOf(answer: String?): Seen? {
    val parts = answer?.trim('"')?.split(' ') ?: return null
    val from = parts.getOrNull(0)?.toIntOrNull() ?: return null
    val to = parts.getOrNull(1)?.toIntOrNull() ?: return null
    return Seen(from, to)
}

/**
 * Finds the sentence in the text of the page (white space collapsed, as the server's is), by the words beside it and
 * then the place in the chapter, and answers "from to": the first of its characters on screen and the first after
 * those that is not; "0 0" when none is, "" when the words are not there.
 */
internal object VoiceLook {
    fun script(sentence: VoiceSentence): String {
        val args =
            listOf(sentence.text, sentence.before, sentence.after).joinToString(",") { JsonPrimitive(it).toString() }
        return "($FUNCTION)($args,${sentence.progression});"
    }

    private val FUNCTION =
        """
        function (text, before, after, progression) {
          var all = "", nodes = [], offsets = [];
          (function walk(node) {
            if (node.nodeType === 3) {
              for (var i = 0; i < node.data.length; i++) {
                var c = node.data.charAt(i);
                if (/\s/.test(c)) {
                  if (all === "" || all.charAt(all.length - 1) === " ") continue;
                  c = " ";
                }
                all += c;
                nodes.push(node);
                offsets.push(i);
              }
            } else if (!/^(script|style)$/i.test(node.nodeName)) {
              for (var child = node.firstChild; child; child = child.nextSibling) walk(child);
            }
          })(document.body);
          var lead = before.trim(), tail = after.trim();
          var best = -1, score = -1, away = 0;
          for (var at = all.indexOf(text); at >= 0; at = all.indexOf(text, at + 1)) {
            var s = 0, left = all.slice(0, at).trim(), right = all.slice(at + text.length).trim();
            while (s < lead.length && left.charAt(left.length - 1 - s) === lead.charAt(lead.length - 1 - s)) s++;
            for (var r = 0; r < tail.length && right.charAt(r) === tail.charAt(r); r++) s++;
            var d = Math.abs(at / all.length - progression);
            if (s > score || (s === score && d < away)) { best = at; score = s; away = d; }
          }
          if (best < 0) return "";
          var range = document.createRange(), from = -1, to = text.length;
          for (var k = 0; k < text.length; k++) {
            range.setStart(nodes[best + k], offsets[best + k]);
            range.setEnd(nodes[best + k], offsets[best + k] + 1);
            var box = range.getClientRects()[0];
            if (!box) continue;
            var on = box.left >= -1 && box.left < window.innerWidth - 1 && box.top >= -1 && box.top < window.innerHeight - 1;
            if (on && from < 0) from = k;
            if (!on && from >= 0) { to = k; break; }
          }
          return from < 0 ? "0 0" : from + " " + to;
        }
        """.trimIndent()
}
