package app.moreader.data.reading

import android.content.SharedPreferences

/** The pace is the median of this many pages. */
const val MAX_SAMPLES = 50

/** Nothing is said before this many pages. */
const val MIN_SAMPLES = 5

/** Seconds per page (the median), or null with too few pages. The same rule as `web/src/lib/reading/pace.ts`. */
fun medianPace(samples: List<Double>): Double? {
    if (samples.size < MIN_SAMPLES) return null
    val sorted = samples.sorted()
    val half = sorted.size / 2
    return if (sorted.size % 2 == 1) sorted[half] else (sorted[half - 1] + sorted[half]) / 2
}

/** The last page times of this phone, per kind of book (`epub`, `pdf`, `comic`). */
interface PaceStore {
    fun samples(kind: String): List<Double>

    fun add(
        kind: String,
        seconds: Double,
    )
}

class PrefsPaceStore(
    private val prefs: SharedPreferences,
) : PaceStore {
    override fun samples(kind: String): List<Double> =
        prefs
            .getString(kind, null)
            ?.split(',')
            ?.mapNotNull { it.toDoubleOrNull() }
            .orEmpty()

    override fun add(
        kind: String,
        seconds: Double,
    ) {
        val next = (samples(kind) + seconds).takeLast(MAX_SAMPLES)
        prefs.edit().putString(kind, next.joinToString(",")).apply()
    }
}
