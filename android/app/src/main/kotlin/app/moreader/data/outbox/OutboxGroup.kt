package app.moreader.data.outbox

/** What a row of the outbox is about. The names are stored ([GivenUp]). */
enum class OutboxGroup {
    Listening,
    Positions,

    /** Reviews, ratings and reading dates. */
    Reviews,
    Folders,
    Hidden,

    /** Highlights and bookmarks. */
    Marks,
    Clippings,

    /** Settings, the libraries to show, the reading goal. */
    Settings,

    /** A kind this version does not know. */
    Other,
    ;

    companion object {
        fun of(kind: String): OutboxGroup =
            when (kind) {
                "listening", "reading" -> Listening
                "progress_put" -> Positions
                "journal_review" -> Reviews
                "libraries_put", "settings_patch", "reading_goal_put" -> Settings
                else -> PREFIXES.firstOrNull { (prefix, _) -> kind.startsWith(prefix) }?.second ?: Other
            }

        private val PREFIXES =
            listOf(
                "review_" to Reviews,
                "read_" to Reviews,
                "collection_" to Folders,
                "hidden_" to Hidden,
                "bookmark_" to Marks,
                "annotation_" to Marks,
                "clipping_" to Clippings,
                // The words that were looked up: a small thing beside the books, like a setting.
                "word_" to Settings,
            )
    }
}

/**
 * Which rows wait for which (ADR 0015, amendment 4): a row that cannot go out holds back the later rows of its own lane
 * and nothing else. Within a lane one row may need the one before it (a folder must exist before works are put in it).
 */
internal class Lanes {
    private val blocked = mutableSetOf<String>()

    /** Whether a row before one of [kind] has not gone out and must go first. */
    fun waits(kind: String): Boolean {
        val lane = laneOf(kind) ?: return false
        // The highlight a quote was copied from goes first.
        return lane in blocked || (lane == OutboxGroup.Clippings.name && OutboxGroup.Marks.name in blocked)
    }

    fun block(kind: String) {
        laneOf(kind)?.let(blocked::add)
    }

    /** Null for a row that waits for no other one and that none waits for. */
    private fun laneOf(kind: String): String? =
        when (val group = OutboxGroup.of(kind)) {
            OutboxGroup.Listening, OutboxGroup.Positions -> null
            OutboxGroup.Settings, OutboxGroup.Other -> kind
            else -> group.name
        }
}
