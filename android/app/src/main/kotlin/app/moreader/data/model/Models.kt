package app.moreader.data.model

import app.moreader.data.library.FilterFacts
import app.moreader.data.library.SortValues

/** The app's own view of server data: what the UI shows and the cache stores. */
data class Contributor(
    val id: Long,
    val name: String,
    val role: ContributorRole,
)

data class SeriesRef(
    val id: Long,
    val name: String,
    val index: Double?,
)

data class WorkSummary(
    override val id: Long,
    val title: String,
    val subtitle: String?,
    val contributors: List<Contributor>,
    /** Absolute thumbnail URL, or null when the work has no cover. */
    val coverUrl: String?,
    val kinds: List<ItemKind>,
    val missing: Boolean,
    val ratingHalfStars: Int?,
    val readStatus: ReadStatus?,
    val series: SeriesRef?,
    /** Comics: the volume and chapter this work is, when it is one. */
    val volumeNumber: Double? = null,
    val chapterNumber: Double? = null,
    /** What the Library's filter looks at, for a book listed from the device; null otherwise. */
    val facts: FilterFacts? = null,
    /** What the Library sorts by; null for a book that was built without them. */
    val sortValues: SortValues? = null,
    /** Listed from the device, and only there since it was opened: the copy goes when newer ones take its place. */
    val temporary: Boolean = false,
) : LibraryCard {
    override val cardKey: Any get() = id

    /** [sortValues], or at least the title. */
    override val sorting: SortValues get() = sortValues ?: SortValues(id, title)

    fun credited(role: ContributorRole): List<Contributor> = contributors.filter { it.role == role }

    /** "A, B" for the authors, or the first credited people when nobody is marked as author. */
    val authorsLine: String
        get() = (credited(ContributorRole.Author).ifEmpty { contributors }).joinToString(", ") { it.name }
}

data class WorkItem(
    val id: Long,
    val libraryId: Long,
    val kind: ItemKind,
    val filesCount: Int,
    val missing: Boolean,
    val addedAt: Long,
    val durationSeconds: Double?,
    val pages: Int?,
    /** May this user delete it (ADR 0030)? Only a fresh answer of the server says so: it is not cached. */
    val deletable: Boolean = false,
)

data class WorkDetail(
    val summary: WorkSummary,
    /** Absolute URL of the full-size cover, or null. */
    val coverFullUrl: String?,
    /** Plain text: markup from the metadata providers is stripped. */
    val description: String?,
    val isbn: String?,
    val asin: String?,
    val language: String?,
    val publishedYear: Int?,
    val items: List<WorkItem>,
    /** False while only the list-level data is cached (no detail fetched yet). */
    val hasDetail: Boolean,
    val readingDirection: ReadingDirection? = null,
    val ageRating: String? = null,
    val genres: List<String> = emptyList(),
    val tags: List<String> = emptyList(),
    /** The metadata match waits for a person; only those who may identify books are shown this. */
    val needsReview: Boolean = false,
    /** This user may identify the book (ADR 0022). */
    val canIdentify: Boolean = false,
    /** Who last identified it and when (unix seconds); the server tells admins only. */
    val identifiedBy: String? = null,
    val identifiedAt: Long? = null,
    /** Where the description comes from, when it is to be credited. */
    val source: MetadataSource? = null,
)

/** "From AniList": the name to show and its https page (ADR 0029). */
data class MetadataSource(
    val name: String,
    val url: String,
)

data class ContinueItem(
    val itemId: Long,
    val workId: Long,
    val kind: ItemKind,
    val title: String,
    val subtitle: String?,
    val contributors: List<Contributor>,
    val coverUrl: String?,
    val percent: Double,
    val positionSeconds: Double?,
    val durationSeconds: Double?,
    val updatedAt: Long,
    /** The volume after the one that was finished at [updatedAt]: it is opened at its beginning. */
    val next: Boolean = false,
    /** The book's other format, when it was used lately too. */
    val other: ContinueOther? = null,
) {
    /** Places in the item up to this second are of an earlier reading. */
    val since: Long get() = if (next) updatedAt else 0
}

data class ContinueOther(
    val itemId: Long,
    val kind: ItemKind,
)

data class UserInfo(
    val id: Long,
    val username: String,
    val role: Role,
)

data class ServerRecord(
    val id: Long,
    val url: String,
    val name: String,
    val version: String,
    val allowCleartext: Boolean,
)

/** Where the user is in one item: seconds for an audiobook, a page for a comic. */
data class ItemProgress(
    /** 0 to 100. */
    val percent: Double,
    val positionSeconds: Double?,
    /** Comics: 1-based, 0 = not started. */
    val page: Int?,
    /** When the position was saved (unix seconds): the format used last is the one "Read" opens. */
    val updatedAt: Long = 0,
) {
    val finished: Boolean get() = percent >= 99.0
}
