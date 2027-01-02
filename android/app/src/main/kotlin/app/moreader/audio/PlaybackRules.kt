package app.moreader.audio

import kotlin.math.abs
import kotlin.math.max
import kotlin.math.sqrt

/*
 * The player's small rules (ADR 0039, slice 1), without Android and without IO.
 */

/** Going back a little after a pause, by how long it was. */
object Rewind {
    fun seconds(pauseMs: Long): Double =
        when {
            pauseMs < 10_000 -> 0.0
            pauseMs < 60_000 -> 3.0
            pauseMs < 5 * 60_000 -> 10.0
            pauseMs < 30 * 60_000 -> 20.0
            else -> 30.0
        }

    /** A position further than this from where the pause was noted was moved by somebody: nothing is taken back. */
    const val MOVED_S = 2.0

    /**
     * Where playing goes on, at [positionS] after a pause noted at [markS] [pauseMs] ago, of which [alreadyS] were
     * taken back then. Never before [chapterStartS]; null when nothing changes.
     */
    fun target(
        positionS: Double,
        markS: Double,
        alreadyS: Double,
        pauseMs: Long,
        chapterStartS: Double,
    ): Double? {
        if (abs(positionS - markS) > MOVED_S) return null
        val back = seconds(pauseMs) - alreadyS
        if (back <= 0) return null
        val target = max(chapterStartS, positionS - back)
        return target.takeIf { it < positionS - 0.1 }
    }
}

/** Which jumps can be undone, and "Where I was". */
object Jumps {
    /** A move this long is a jump however it was made. */
    const val LONG_S = 60.0

    /** Jumps this close after each other are one search for a place: "Back to" stays where it began. */
    const val SERIES_MS = 10_000L

    /** The offer goes after this much listening at the new place. */
    const val OFFER_MS = 60_000L

    /** Marks kept per book. */
    const val KEPT = 100

    /** Two marks closer than this are one. */
    const val SAME_S = 5.0

    /** [explicit]: to a chapter, a bookmark or along the bar, not with the skip buttons. */
    fun isJump(
        fromS: Double,
        toS: Double,
        explicit: Boolean,
    ): Boolean = abs(toS - fromS) > if (explicit) 1.0 else LONG_S
}

object SleepRules {
    /** From this long after the timer fired, a shake does nothing any more. */
    const val AFTER_MS = 30_000L

    /** Skip silence is off for this long (of listening) before the chapter the timer waits for ends. */
    const val LAST_SECONDS_MS = 30_000L

    /** Whether silences may be skipped now: not near the end of a chapter the timer waits for, or its last word is cut. */
    fun skipSilence(
        wanted: Boolean,
        timer: SleepTimer?,
        positionS: Double,
        speed: Float,
    ): Boolean = wanted && !(timer is SleepTimer.AtPosition && (timer.endS - positionS) * 1000 / speed <= LAST_SECONDS_MS)

    /** Where the place goes back to when the timer fired at [positionS]: by the fade, within the chapter. */
    fun backFrom(
        positionS: Double,
        speed: Float,
        chapterStartS: Double,
    ): Double = max(chapterStartS, positionS - SleepTimer.FADE_MS / 1000.0 * speed)

    /**
     * The end a restarted "end of chapter" timer waits for: this chapter's, or the next one's when this one is about to
     * end (it just fired there and went back by the fade).
     */
    fun restartEnd(
        timeline: Timeline,
        chapters: List<Chapter>,
        positionS: Double,
        speed: Float,
    ): Double {
        val end = Chapters.currentSectionEnd(timeline, chapters, positionS)
        if ((end - positionS) * 1000 / speed > LAST_SECONDS_MS) return end
        return Chapters.currentSectionEnd(timeline, chapters, timeline.clamp(end + 0.5))
    }
}

/**
 * Tells a shake from the accelerometer's samples (m/s², gravity included): two hard pushes within a second, so that a
 * bump or turning over in bed is not one.
 */
class ShakeDetector(
    private val threshold: Double = 2.2,
) {
    private var firstAtMs: Long? = null
    private var lastAtMs = 0L

    fun sample(
        x: Float,
        y: Float,
        z: Float,
        atMs: Long,
    ): Boolean {
        val g = sqrt((x * x + y * y + z * z).toDouble()) / GRAVITY
        if (g < threshold) return false
        val first = firstAtMs
        if (first == null || atMs - first > WINDOW_MS) {
            firstAtMs = atMs
            lastAtMs = atMs
            return false
        }
        // One push lasts several samples.
        if (atMs - lastAtMs < APART_MS) return false
        firstAtMs = null
        return true
    }

    private companion object {
        const val GRAVITY = 9.81
        const val WINDOW_MS = 1_000L
        const val APART_MS = 150L
    }
}
