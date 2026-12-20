package app.moreader.audio

/*
 * An audiobook with several files plays as ONE timeline (same rules as web/src/lib/player/timeline.ts):
 * position 0 is the start of the first file and the total is the sum of the durations. Pure math,
 * no player: the service feeds it durations and positions.
 */

/** One file of the book: its id and length in seconds (0 when the scanner could not read it). */
data class TrackSpec(
    val fileId: Long,
    val durationS: Double,
    val title: String,
)

/** Where a timeline position falls: the track and the offset into it, in seconds. */
data class TrackPosition(
    val index: Int,
    val offsetS: Double,
)

class Timeline(
    val tracks: List<TrackSpec>,
) {
    /** Seconds per track (0 when unknown). */
    val durations: List<Double> = tracks.map { usable(it.durationS) }

    /** Start of each track on the timeline. */
    val offsets: List<Double> =
        buildList {
            var sum = 0.0
            for (d in durations) {
                add(sum)
                sum += d
            }
        }

    /** Sum of the durations. */
    val totalS: Double = durations.sum()

    fun clamp(position: Double): Double = if (position.isFinite()) position.coerceIn(0.0, totalS) else 0.0

    /**
     * The track a position falls in. A position on the boundary belongs to the next track; at or
     * past the end it is the end of the last track. Tracks of unknown length are skipped, unless
     * every length is unknown.
     */
    fun locate(position: Double): TrackPosition {
        if (tracks.isEmpty()) return TrackPosition(0, 0.0)
        if (totalS == 0.0) return TrackPosition(0, if (position.isFinite()) position.coerceAtLeast(0.0) else 0.0)
        val p = clamp(position)
        for (i in tracks.indices) {
            if (durations[i] > 0 && p < offsets[i] + durations[i]) return TrackPosition(i, p - offsets[i])
        }
        var last = tracks.lastIndex
        while (last > 0 && durations[last] == 0.0) last--
        return TrackPosition(last, durations[last])
    }

    /** The timeline position of [offsetS] seconds into track [index]. */
    fun toPosition(
        index: Int,
        offsetS: Double,
    ): Double {
        val start = offsets.getOrElse(index) { 0.0 }
        val length = durations.getOrElse(index) { 0.0 }
        val inside = if (offsetS.isFinite()) (if (length > 0) minOf(offsetS, length) else offsetS).coerceAtLeast(0.0) else 0.0
        return start + inside
    }

    /** [deltaS] seconds from [position] (negative to rewind), kept inside the book. */
    fun skip(
        position: Double,
        deltaS: Double,
    ): Double = clamp(position + deltaS)

    /** The timeline after the player learned the real length of one track. */
    fun withDuration(
        index: Int,
        seconds: Double,
    ): Timeline {
        val next = usable(seconds)
        if (index !in tracks.indices || next == 0.0 || next == durations[index]) return this
        return Timeline(tracks.mapIndexed { i, t -> if (i == index) t.copy(durationS = next) else t })
    }

    /**
     * Where to start playing: the saved position, unless the book was finished (or the position is
     * nonsense), then the beginning.
     */
    fun resumePosition(saved: SavedPosition?): Double {
        val seconds = saved?.positionS ?: return 0.0
        if (saved.percent >= 99) return 0.0
        val p = clamp(seconds)
        return if (totalS > 0 && p >= totalS - 1) 0.0 else p
    }

    private companion object {
        fun usable(seconds: Double?): Double = if (seconds != null && seconds.isFinite() && seconds > 0) seconds else 0.0
    }
}

data class SavedPosition(
    val positionS: Double?,
    val percent: Double,
)

data class Chapter(
    val title: String,
    /** Start on the timeline, seconds. */
    val startS: Double,
)

object Chapters {
    /** The chapters that have a start time, in order, from the API rows. */
    fun fromRows(
        rows: List<Pair<String, Double?>>,
        totalS: Double,
    ): List<Chapter> =
        rows
            .mapNotNull { (title, start) -> start?.let { Chapter(title, it) } }
            .filter { it.startS >= 0 && (totalS <= 0 || it.startS < totalS) }
            .sortedBy { it.startS }

    /** A book without a chapter list: each file is a chapter. Files of unknown length are left out. */
    fun fromTracks(timeline: Timeline): List<Chapter> =
        timeline.tracks.indices
            .filter { timeline.durations[it] > 0 }
            .map { i -> Chapter(timeline.tracks[i].title.ifBlank { "Part ${i + 1}" }, timeline.offsets[i]) }

    /** Index of the chapter that contains [position], or -1 when there are none (or before the first). */
    fun indexAt(
        chapters: List<Chapter>,
        position: Double,
    ): Int {
        var found = -1
        for (i in chapters.indices) {
            if (chapters[i].startS <= position + 0.001) found = i else break
        }
        return found
    }

    /** Where chapter [index] ends: the start of the next one, or the end of the book. */
    fun endOf(
        chapters: List<Chapter>,
        index: Int,
        totalS: Double,
    ): Double = if (index + 1 < chapters.size) chapters[index + 1].startS else totalS

    /**
     * The end of what is playing now, for the "end of chapter" sleep timer: the end of the current
     * chapter, or (a book without chapters) the end of the current file.
     */
    fun currentSectionEnd(
        timeline: Timeline,
        chapters: List<Chapter>,
        position: Double,
    ): Double {
        val c = indexAt(chapters, position)
        if (c >= 0) return endOf(chapters, c, timeline.totalS)
        val index = timeline.locate(position).index
        return timeline.offsets.getOrElse(index) { 0.0 } + timeline.durations.getOrElse(index) { 0.0 }
    }

    /** "Previous chapter": the start of this one, or of the one before when it just began. */
    fun previousStart(
        chapters: List<Chapter>,
        position: Double,
    ): Double {
        val i = indexAt(chapters, position)
        if (i < 0) return 0.0
        return if (position - chapters[i].startS > 3 || i == 0) chapters[i].startS else chapters[i - 1].startS
    }

    /** The start of the next chapter, or null at the last one. */
    fun nextStart(
        chapters: List<Chapter>,
        position: Double,
    ): Double? = chapters.getOrNull(indexAt(chapters, position) + 1)?.startS
}
