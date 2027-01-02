package app.moreader.data.reading

import java.util.UUID

/** A page open for less than this does not count. */
const val MIN_PAGE_MS = 3_000L

/** A page open for longer counts as this long. */
const val MAX_PAGE_MS = 120_000L

/** Chunks go out at most this often, and on leaving. */
const val SEND_EVERY_MS = 60_000L

/** The most words a chunk carries (the server refuses more). */
const val MAX_WORDS = 100_000

data class TrackedPage(
    /** Which page it is: the same id again is the same page. */
    val id: String,
    /** Words on it, null when the text is not known. */
    val words: Int? = null,
    /** Book pages on screen (2 in a spread). */
    val pages: Int = 1,
    /** Scroll mode: the part of the book on screen. Same page until less than half of the first is left. */
    val window: ClosedFloatingPointRange<Double>? = null,
)

/** A piece of reading time on its way to `POST /items/{id}/reading`. */
data class ReadingChunk(
    /** Unix seconds. */
    val startedAt: Long,
    val seconds: Int,
    val words: Int?,
    val clientId: String,
)

/**
 * Times what is read, from page shown to page left, and cuts it into chunks (ADR 0039, slice 3). Pure: every call says
 * what time it is. The same rules as `web/src/lib/reading/tracker.ts`; both are held to its `tracker.table.json`.
 */
class ReadingTracker(
    private val newClientId: () -> String = { UUID.randomUUID().toString() },
    /** The seconds one book page took, from pages that were turned: for the time left. */
    private val onSample: (Double) -> Unit = {},
) {
    private class Open(
        val page: TrackedPage,
        /** Time counted up to [since]. */
        var ms: Long = 0,
        /** Of [ms] (capped), what is in [pending] already. */
        var committed: Long = 0,
        /** The clock runs from here, null while it stands. */
        var since: Long? = null,
        /** Where the uncommitted time began. */
        var from: Long? = null,
        /** Read aloud was on while it was shown: its time says nothing about the reader's pace. */
        var spoken: Boolean = false,
    )

    private var open: Open? = null
    private var hidden = false

    /** While read aloud speaks: counted up to here. */
    private var spokeAt: Long? = null
    private var pending = 0L
    private var words: Int? = null
    private var startedAt: Long? = null
    private var sentAt: Long? = null

    /**
     * A page is on screen. [turned]: the one before was left by turning the page (or by read aloud going on), not by a
     * jump: only then do its words and its time per page count.
     */
    fun shown(
        now: Long,
        page: TrackedPage,
        turned: Boolean,
    ): ReadingChunk? {
        if (sentAt == null) sentAt = now
        if (open?.let { samePage(it.page, page) } == true) return tick(now)
        close(now, turned)
        val running = !hidden && spokeAt == null
        open = Open(page, since = now.takeIf { running }, spoken = spokeAt != null)
        return tick(now)
    }

    /** The page is left with none after it: the reader closed, or a visit began. */
    fun leave(now: Long): ReadingChunk? {
        speech(now)
        close(now, turned = false)
        return cut(now)
    }

    /** The screen went away. Read aloud goes on counting. */
    fun hide(now: Long): ReadingChunk? {
        hidden = true
        speech(now)
        if (spokeAt == null) stop(now)
        return cut(now)
    }

    /** The screen is back. */
    fun unhide(now: Long) {
        hidden = false
        val page = open ?: return
        if (spokeAt == null && page.since == null) page.since = now
    }

    /** Read aloud began or stopped speaking. */
    fun speaking(
        now: Long,
        on: Boolean,
    ): ReadingChunk? {
        if (sentAt == null) sentAt = now
        if (on) {
            if (spokeAt == null) {
                stop(now)
                open?.spoken = true
                spokeAt = now
            }
            return tick(now)
        }
        if (spokeAt == null) return null
        speech(now)
        spokeAt = null
        if (!hidden) open?.since = now
        return cut(now)
    }

    /** Call now and then: sends what is owed once a minute. */
    fun tick(now: Long): ReadingChunk? {
        speech(now)
        val sent = sentAt ?: return null
        return if (now - sent >= SEND_EVERY_MS) cut(now) else null
    }

    private fun samePage(
        open: TrackedPage,
        next: TrackedPage,
    ): Boolean {
        if (open.id == next.id) return true
        val a = open.window ?: return false
        val b = next.window ?: return false
        val size = a.endInclusive - a.start
        val overlap = minOf(a.endInclusive, b.endInclusive) - maxOf(a.start, b.start)
        return size > 0 && overlap >= size / 2
    }

    /** Count what read aloud has spoken so far. A suspended phone speaks nothing. */
    private fun speech(now: Long) {
        val from = spokeAt ?: return
        val ms = (now - from).coerceIn(0, MAX_PAGE_MS)
        if (ms > 0) {
            if (startedAt == null) startedAt = from
            pending += ms
        }
        spokeAt = now
    }

    /** Stop the page's clock and count the page if it has been open long enough. */
    private fun stop(now: Long) {
        val page = open ?: return
        val since = page.since ?: return
        if (page.from == null) page.from = since
        page.ms += (now - since).coerceAtLeast(0)
        page.since = null
        val total = minOf(page.ms, MAX_PAGE_MS)
        if (total < MIN_PAGE_MS) return
        if (total > page.committed) {
            if (startedAt == null) startedAt = page.from
            pending += total - page.committed
            page.committed = total
        }
        page.from = null
    }

    private fun close(
        now: Long,
        turned: Boolean,
    ) {
        speech(now)
        stop(now)
        val page = open ?: return
        open = null
        if (!turned) return
        val total = minOf(page.ms, MAX_PAGE_MS)
        if (total < MIN_PAGE_MS && !page.spoken) return
        page.page.words?.let { words = (words ?: 0) + it }
        if (!page.spoken) onSample(total / 1000.0 / page.page.pages.coerceAtLeast(1))
    }

    private fun cut(now: Long): ReadingChunk? {
        val seconds = minOf(3600, pending / 1000).toInt()
        if (seconds < 1) return null
        val chunk = ReadingChunk((startedAt ?: now) / 1000, seconds, words?.coerceAtMost(MAX_WORDS), newClientId())
        pending -= seconds * 1000L
        words = null
        startedAt = now.takeIf { pending > 0 }
        sentAt = now
        return chunk
    }
}
