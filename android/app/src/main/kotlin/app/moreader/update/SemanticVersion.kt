package app.moreader.update

/**
 * A released version, `X.Y.Z` (a release tag may carry a leading `v`). Anything with a suffix (`-rc.1`) is not a
 * release the updater offers: [parse] answers null for it. A test build can run one, see [isNewerThan].
 */
data class SemanticVersion(
    val major: Int,
    val minor: Int,
    val patch: Int,
) : Comparable<SemanticVersion> {
    /** The `versionCode` of the build of this version, before the per-ABI digit ([versionCodeOf]). */
    val baseVersionCode: Int get() = major * 1_000_000 + minor * 10_000 + patch * 100

    override fun compareTo(other: SemanticVersion): Int = compareValuesBy(this, other, { it.major }, { it.minor }, { it.patch })

    /**
     * Whether this release is newer than the build named [running]. A release candidate `X.Y.Z-rc.N` is older than
     * X.Y.Z itself and newer than everything before it.
     */
    fun isNewerThan(running: String): Boolean {
        val base = parse(running.substringBefore('-')) ?: return false
        return this > base || ('-' in running && this == base)
    }

    override fun toString() = "$major.$minor.$patch"

    companion object {
        private val PATTERN = Regex("""v?(\d{1,6})\.(\d{1,6})\.(\d{1,6})""")

        private val BUILD = Regex("""(\d{1,3}\.\d{1,2}\.\d{1,2})(?:-rc\.?([1-9]\d?))?""")

        /**
         * The `versionCode` of a build named `X.Y.Z` or `X.Y.Z-rc.N`, before the per-ABI digit: a release candidate
         * sits just below its release (0.1.5-rc.1 is 10401, 0.1.5 is 10500). `app/build.gradle.kts` computes the same
         * number with its own few lines (a build script cannot use app code); `SemanticVersionTest` checks that they
         * agree on the version being built.
         */
        fun versionCodeOf(name: String): Int? {
            val match = BUILD.matchEntire(name) ?: return null
            val release = parse(match.groupValues[1])?.baseVersionCode ?: return null
            val candidate = match.groupValues[2]
            return if (candidate.isEmpty()) release else release - 100 + candidate.toInt()
        }

        fun parse(text: String): SemanticVersion? {
            val (major, minor, patch) = PATTERN.matchEntire(text.trim())?.destructured ?: return null
            return SemanticVersion(major.toInt(), minor.toInt(), patch.toInt())
        }
    }
}
