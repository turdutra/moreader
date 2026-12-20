package app.moreader.audio

/** The sleep timer the player offers: 15/30/45/60 minutes, or the end of the chapter. */
sealed interface SleepSpec {
    data class Minutes(
        val minutes: Int,
    ) : SleepSpec

    data object EndOfChapter : SleepSpec

    companion object {
        val MINUTES = listOf(15, 30, 45, 60)
    }
}

/** A running timer. Pure state: the player asks it on every tick what to do. */
sealed interface SleepTimer {
    data class At(
        val endsAtMs: Long,
    ) : SleepTimer

    data class AtPosition(
        val endS: Double,
    ) : SleepTimer

    companion object {
        /** How close to a chapter end counts as "at the end" (ticks arrive a few times a second). */
        const val END_SLACK_S = 0.4

        /** The volume fades out over this long before the timer fires. */
        const val FADE_MS = 15_000L

        /**
         * Starts a timer. For [SleepSpec.EndOfChapter] pass [sectionEndS], where the current chapter (or
         * file) ends on the timeline; null when it cannot be known.
         */
        fun start(
            spec: SleepSpec,
            nowMs: Long,
            sectionEndS: Double?,
        ): SleepTimer? =
            when (spec) {
                is SleepSpec.Minutes -> if (spec.minutes > 0) At(nowMs + spec.minutes * 60_000L) else null
                SleepSpec.EndOfChapter -> sectionEndS?.takeIf { it.isFinite() }?.let(::AtPosition)
            }
    }
}

/** What the player should do on a tick of the sleep timer. */
data class SleepTick(
    /** 1.0 normally, falling to 0.0 as the timer runs out. */
    val volume: Float,
    /** Pause now (and put the volume back). */
    val fire: Boolean,
)

/**
 * [positionS] is the timeline position and [speed] the playback speed: at 2x the last 15 seconds of
 * a chapter pass in 7.5 seconds of wall clock, so the chapter fade is measured in book seconds
 * scaled by speed.
 */
fun SleepTimer?.tick(
    nowMs: Long,
    positionS: Double,
    speed: Float = 1f,
): SleepTick {
    when (this) {
        null -> {
            return SleepTick(1f, false)
        }

        is SleepTimer.At -> {
            val left = endsAtMs - nowMs
            return SleepTick(fadeFor(left), left <= 0)
        }

        is SleepTimer.AtPosition -> {
            val leftMs = ((endS - positionS) * 1000 / speed.coerceAtLeast(0.1f)).toLong()
            return SleepTick(fadeFor(leftMs), positionS >= endS - SleepTimer.END_SLACK_S)
        }
    }
}

private fun fadeFor(leftMs: Long): Float =
    when {
        leftMs <= 0 -> 0f
        leftMs >= SleepTimer.FADE_MS -> 1f
        else -> leftMs.toFloat() / SleepTimer.FADE_MS
    }

/** Milliseconds left on a minutes timer (0 when due); null for the chapter timer or no timer. */
fun SleepTimer?.remainingMs(nowMs: Long): Long? = (this as? SleepTimer.At)?.let { (it.endsAtMs - nowMs).coerceAtLeast(0) }
