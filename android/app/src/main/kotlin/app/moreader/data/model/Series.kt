package app.moreader.data.model

/** A series as the grid shows it. */
data class SeriesSummary(
    val id: Long,
    val name: String,
    val workCount: Int,
    val finishedCount: Int,
    /** Absolute thumbnail URL of the work that stands for the series, or null. */
    val coverUrl: String?,
)

data class SeriesPage(
    val total: Long,
    val offset: Int,
    val items: List<SeriesSummary>,
)

/** One volume, chapter or book of a series. */
data class SeriesVolume(
    val workId: Long,
    /** The item to open (a comic that is on disk, else any item), or null when there is none. */
    val itemId: Long?,
    val title: String,
    val subtitle: String?,
    val volumeNumber: Double?,
    val chapterNumber: Double?,
    val kinds: List<ItemKind>,
    val missing: Boolean,
    val readStatus: ReadStatus?,
    /** 0 to 100, null when never opened. */
    val progressPercent: Double?,
    val coverUrl: String?,
    /** The last volume and chapter of a file that holds a range; not stored on the phone. */
    val volumeEnd: Double? = null,
    val chapterEnd: Double? = null,
) {
    val finished: Boolean get() = readStatus == ReadStatus.Finished || (progressPercent ?: 0.0) >= 99.5
    val isComic: Boolean get() = ItemKind.Comic in kinds
    val readable: Boolean get() = itemId != null && !missing
}

data class SeriesDetail(
    val id: Long,
    val name: String,
    val workCount: Int,
    val finishedCount: Int,
    val authors: List<String>,
    val genres: List<String>,
    val tags: List<String>,
    val ageRating: String?,
    val readingDirection: ReadingDirection?,
    val coverUrl: String?,
    /** In the server's reading order: by volume, then chapter, then title; specials last. */
    val volumes: List<SeriesVolume>,
    val description: String? = null,
    val publishedYear: Int? = null,
    val source: MetadataSource? = null,
    /** From the server only: offline, and with an older server, there is none. */
    val completeness: SeriesCompleteness? = null,
)

/** What there is of a series and what is missing (ADR 0039). */
data class SeriesCompleteness(
    val missing: List<String> = emptyList(),
    val status: String? = null,
    val totalVolumes: Int? = null,
    val totalChapters: Int? = null,
    val unit: String? = null,
    val have: Int? = null,
)
