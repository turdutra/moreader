package app.moreader.ui.reader

import android.os.SystemClock
import app.moreader.audio.PlaybackPort
import app.moreader.audio.PlayerChoices
import app.moreader.audio.PlayerStatus
import app.moreader.data.instep.Spoken
import app.moreader.data.instep.VoiceBook
import app.moreader.data.instep.VoiceClock
import app.moreader.data.instep.VoiceSource
import app.moreader.data.instep.at
import app.moreader.data.instep.firstFrom
import app.moreader.data.instep.holding
import app.moreader.data.instep.isSure
import app.moreader.data.instep.startAfter
import app.moreader.feature.reader.VoiceFollow
import app.moreader.feature.reader.VoiceState
import app.moreader.feature.reader.locator.BookPosition
import app.moreader.marks.mark
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlin.math.ceil

/**
 * The position is looked at this often, and at the moment the next sentence starts. Not in step with a player that wakes
 * every 250 ms: now and then a look must come just after it woke, for [VoiceClock] to know where the voice is.
 */
private const val TICK_MS = 230L

/** Rounding may bring us there a little early: it is not asked more often than this. */
private const val SHORTEST_MS = 10L

/** A chapter whose sentences could not be had is asked for again after this long. */
private const val RETRY_MS = 5_000L

/** A page before the text begins (the cover, the contents) is looked past, this many files at most. */
private const val LOOK_AHEAD = 4

/**
 * "Listen" from an ebook's page (ADR 0040, level 2): the audiobook's own player plays, and this says which sentence it
 * speaks, and saves the place in the text while the page goes with it. It touches no view: the reader marks and turns
 * when it is on screen.
 */
class VoiceFollower(
    private val ebookId: Long,
    private val scope: CoroutineScope,
    private val source: VoiceSource,
    private val player: PlaybackPort,
    /** The place in the text while following, for the reader's own saver. */
    private val save: (BookPosition) -> Unit,
    /** Returns when the book's first page is on screen: what it needs comes over the same line. */
    private val firstPage: suspend () -> Unit = {},
    nowMs: () -> Long = SystemClock::elapsedRealtime,
) : VoiceFollow {
    private val clock = VoiceClock(nowMs)
    private val _state = MutableStateFlow(VoiceState(speeds = PlayerChoices.SPEEDS))
    override val state: StateFlow<VoiceState> = _state.asStateFlow()

    private var book: VoiceBook? = null
    private var allowed = false
    private var placeOf: ((String, Double) -> BookPosition?)? = null
    private val chapters = HashMap<Int, List<Spoken>>()
    private val loading = HashSet<Int>()

    /** All sentences that are there, by when they start: made anew only when a chapter arrives. */
    private var sorted: List<Spoken> = emptyList()
    private var opening: Job? = null
    private var starting: Job? = null
    private var ticking: Job? = null

    /** The sentence whose place was saved last. */
    private var saved: Spoken? = null

    /** The user has moved through the book by hand: an audiobook that was already playing does not take the page from them. */
    private var byHand = false

    /** Whether there is a "Listen" at all: not while just looking, nor on a visit to a clipping. */
    fun allow(on: Boolean) {
        if (on == allowed) return
        allowed = on
        if (!on) {
            opening?.cancel()
            end()
            _state.update { it.copy(offered = false) }
            return
        }
        opening =
            scope.launch {
                val found =
                    book ?: run {
                        firstPage()
                        source.open(ebookId)
                    } ?: return@launch
                book = found
                _state.update { it.copy(offered = true) }
                mark { "voice.offered" }
                // The audiobook of this book already plays: the page goes with it at once.
                val now = player.state.value
                if (now.itemId == found.audioId && now.playing && now.visitReturnS == null) follow()
            }
    }

    override fun opened(placeOf: (href: String, progression: Double) -> BookPosition?) {
        this.placeOf = placeOf
        saved = null
    }

    override fun listen(page: BookPosition?) {
        val found = book ?: return
        val chapter = page?.let { found.map.chapterOf(it.href) } ?: return
        val first = found.map.anchors.firstOrNull() ?: return
        val from = if (chapter < first.chapter) first.chapter else chapter
        val progression = if (from == chapter) page.progression ?: 0.0 else 0.0
        start {
            for (index in from until from + LOOK_AHEAD) {
                val sentences = load(index) ?: return@start null
                val spoken = if (index == from) sentences.firstFrom(progression) else sentences.firstOrNull()
                if (spoken != null) return@start spoken
            }
            null
        }
    }

    override fun listenFrom(
        selected: String,
        before: String,
        after: String,
        at: BookPosition?,
    ) {
        val found = book ?: return
        val chapter = at?.let { found.map.chapterOf(it.href) } ?: return
        val progression = at.progression ?: 0.0
        start {
            val sentences = load(chapter) ?: return@start null
            sentences.holding(selected, before, after, progression) ?: sentences.firstFrom(progression)
        }
    }

    /** Finds a sentence and plays from it. */
    private fun start(find: suspend () -> Spoken?) {
        mark { "voice.tap" }
        starting?.cancel()
        ticking?.cancel()
        saved = null
        _state.update { it.copy(on = true, following = true, playing = false, sentence = null, failed = false) }
        starting =
            scope.launch {
                val spoken = find()
                val found = book
                if (spoken == null || found == null) {
                    _state.update { it.copy(failed = true) }
                    return@launch
                }
                player.playFrom(found.audioId, spoken.start)
                tick()
            }
    }

    private fun follow() {
        saved = null
        _state.update { it.copy(on = true, following = !byHand, failed = false) }
        tick()
    }

    override fun positionNow() = player.state.value.let { clock.at(player.positionNow(), it.playing, it.speed) }

    override fun letGo() {
        byHand = true
        if (_state.value.on) _state.update { it.copy(following = false) }
    }

    override fun back() {
        if (!_state.value.on) return
        saved = null
        _state.update { it.copy(following = true) }
    }

    override fun toggle() {
        if (book?.audioId == player.state.value.itemId) player.toggle()
    }

    override fun setSpeed(speed: Float) = player.setSpeed(speed)

    override fun stop() {
        if (!_state.value.on) return
        if (book?.audioId == player.state.value.itemId) player.pause()
        end()
    }

    /** No longer listening from the page; the player goes on as it is. */
    private fun end() {
        starting?.cancel()
        ticking?.cancel()
        saved = null
        _state.update { VoiceState(offered = it.offered, speeds = it.speeds) }
    }

    private fun tick() {
        ticking?.cancel()
        ticking =
            scope.launch {
                while (true) {
                    val now = player.state.value
                    look()
                    // A player that stands still says when it goes on, or is moved.
                    if (now.playing) delay(untilNextLook(now.speed)) else player.state.first { it != now }
                }
            }
    }

    /** A sentence is marked when it starts, not at the next of the looks that come every so often. */
    private fun untilNextLook(speed: Float): Long {
        val seconds = positionNow()
        val next = sorted.startAfter(seconds) ?: return TICK_MS
        return ceil((next - seconds) / speed * 1000).toLong().coerceIn(SHORTEST_MS, TICK_MS)
    }

    private fun look() {
        val found = book ?: return
        val now = player.state.value
        when {
            // Closed, or another book was chosen.
            now.itemId != found.audioId || now.status == PlayerStatus.Idle -> {
                end()
            }

            now.status == PlayerStatus.Error -> {
                _state.update { it.copy(playing = false, failed = true) }
            }

            now.status == PlayerStatus.Ready -> {
                val seconds = positionNow()
                val chapter = found.map.chapterAt(seconds)
                if (chapter != null) {
                    want(chapter)
                    want(chapter + 1)
                }
                val spoken = sorted.at(seconds)
                _state.update {
                    it.copy(
                        playing = now.playing,
                        speed = now.speed,
                        failed = false,
                        sentence = spoken?.sentence?.takeIf { sentence -> sentence.isSure() },
                    )
                }
                // A moment of the Journal is visited: nobody reads there, and no place is kept of it (ADR 0023).
                val visited = now.visitReturnS != null
                if (spoken != null && spoken != saved && now.playing && _state.value.following && !visited) {
                    val place = placeOf?.invoke(spoken.sentence.href, spoken.sentence.progression) ?: return
                    saved = spoken
                    save(place)
                }
            }
        }
    }

    /** Has the sentences of a chapter ready before they are spoken. */
    private fun want(index: Int) {
        if (index in chapters || !loading.add(index)) return
        scope.launch {
            val came = load(index) != null
            if (!came) delay(RETRY_MS)
            loading.remove(index)
            // Nobody looks by itself while the player is paused.
            if (came && _state.value.on) look()
        }
    }

    private suspend fun load(index: Int): List<Spoken>? =
        chapters[index] ?: book?.chapter(index)?.also {
            chapters[index] = it
            sorted = chapters.values.flatten().sortedBy { spoken -> spoken.start }
        }
}
