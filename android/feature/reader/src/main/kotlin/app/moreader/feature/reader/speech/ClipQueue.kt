package app.moreader.feature.reader.speech

/**
 * Which sentences to fetch from the speech server, and when to play them. Pure; the web client has the same
 * (`speech/clipQueue.ts`) and both are tested against fixtures/speech/clip-queue.json.
 *
 * A sentence is its own key. One is fetched at a time: the one to be said, then the next ones, one ahead, two once the
 * reader had to wait for a sentence (a slow line). A failed one is asked for once more; failing again, it is given up
 * when it is its turn.
 */
internal class ClipQueue {
    sealed interface Event {
        data class Say(
            val text: String,
            val upcoming: List<String>,
        ) : Event

        data class Ready(
            val text: String,
        ) : Event

        data class Failed(
            val text: String,
        ) : Event

        /** The sentence was spoken to its end. */
        data object Ended : Event

        /** Pause or a jump: be quiet, keep what was fetched. */
        data object Stop : Event

        data object Close : Event
    }

    sealed interface Action {
        data class Fetch(
            val text: String,
        ) : Action

        data class Abort(
            val text: String,
        ) : Action

        data class Drop(
            val text: String,
        ) : Action

        data class Play(
            val text: String,
        ) : Action

        data class GiveUp(
            val text: String,
        ) : Action

        data object Halt : Action
    }

    private enum class State { Loading, Ready, Failed }

    private class Clip(
        var state: State,
        var failures: Int,
    )

    private val clips = LinkedHashMap<String, Clip>()
    private var current: String? = null
    private var ahead: List<String> = emptyList()
    private var depth = 1
    private var playing = false

    /** The sentence before ended by itself: a wait now is heard as a gap. */
    private var finished = false

    fun dispatch(event: Event): List<Action> {
        val out = mutableListOf<Action>()
        when (event) {
            is Event.Say -> {
                halt(out)
                if (finished && clips[event.text]?.state != State.Ready) depth = 2
                finished = false
                current = event.text
                ahead = event.upcoming.filter { it != event.text }
            }

            is Event.Ready -> {
                val clip = clips[event.text]?.takeIf { it.state == State.Loading } ?: return out
                clip.state = State.Ready
            }

            is Event.Failed -> {
                val clip = clips[event.text]?.takeIf { it.state == State.Loading } ?: return out
                clip.state = State.Failed
                clip.failures++
            }

            Event.Ended -> {
                if (playing) {
                    playing = false
                    finished = true
                    current = null
                }
                return out
            }

            Event.Stop -> {
                halt(out)
                current = null
                finished = false
                clips.values.removeAll { it.state == State.Failed }
                return out
            }

            Event.Close -> {
                halt(out)
                current = null
                finished = false
                depth = 1
                for (text in clips.keys.toList()) discard(text, out)
                return out
            }
        }
        plan(out)
        return out
    }

    private fun halt(out: MutableList<Action>) {
        if (playing) out += Action.Halt
        playing = false
    }

    private fun discard(
        text: String,
        out: MutableList<Action>,
    ) {
        when (clips.remove(text)?.state) {
            State.Loading -> out += Action.Abort(text)
            State.Ready -> out += Action.Drop(text)
            State.Failed, null -> Unit
        }
    }

    private fun fetch(
        text: String,
        out: MutableList<Action>,
    ) {
        clips[text] = Clip(State.Loading, clips[text]?.failures ?: 0)
        out += Action.Fetch(text)
    }

    private fun plan(out: MutableList<Action>) {
        val now = current ?: return
        val wanted = (listOf(now) + ahead.take(depth)).distinct()
        for (text in clips.keys.toList()) {
            if (text !in wanted) discard(text, out)
        }
        val clip = clips[now]
        when {
            clip?.state == State.Ready -> {
                if (!playing) {
                    playing = true
                    out += Action.Play(now)
                }
            }

            clip?.state == State.Loading -> {
                return
            }

            clip != null && clip.failures >= ATTEMPTS -> {
                clips.remove(now)
                current = null
                out += Action.GiveUp(now)
                return
            }

            else -> {
                // The sentence to be said now comes before any that is on its way.
                for (text in clips.filterValues { it.state == State.Loading }.keys.toList()) discard(text, out)
                fetch(now, out)
                return
            }
        }
        if (clips.values.any { it.state == State.Loading }) return
        wanted
            .firstOrNull { text ->
                val known = clips[text]
                known == null || (known.state == State.Failed && known.failures < ATTEMPTS)
            }?.let { fetch(it, out) }
    }

    private companion object {
        const val ATTEMPTS = 2
    }
}
