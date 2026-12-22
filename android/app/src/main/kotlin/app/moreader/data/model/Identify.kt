package app.moreader.data.model

/** A possible identity for a book, from one provider (ADR 0022). */
data class Candidate(
    /** `openlibrary`, `googlebooks`, `hardcover`, `audnexus` or, for comics, `anilist`. */
    val provider: String,
    val externalId: String,
    val title: String,
    val subtitle: String? = null,
    val authors: List<String> = emptyList(),
    val year: Int? = null,
    /** Its cover, through the server; null when there is none. */
    val coverUrl: String? = null,
)

/** What a search found, and one line for each provider that failed. */
data class CandidateSearch(
    val candidates: List<Candidate>,
    val problems: List<String>,
)
