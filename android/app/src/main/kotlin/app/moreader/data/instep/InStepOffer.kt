package app.moreader.data.instep

import app.moreader.data.api.InStepDto
import app.moreader.data.api.ProgressInfoDto
import app.moreader.feature.reader.locator.BookPosition

/** The other format's place, offered (ADR 0040). */
data class InStepOffer(
    /** As a moment of the audio. */
    val seconds: Double,
    /** The words of the place. */
    val title: String,
    /** For the reader: where it is in the text. Null for the player. */
    val place: InStepPlace? = null,
    /** It was chosen on the book's page: gone to without asking. */
    val asked: Boolean = false,
)

/** "Read from where you stopped listening" ([read]) or the other way round, for the item to open. */
data class InStepEntry(
    val itemId: Long,
    val read: Boolean,
)

fun InStepDto.toMap() =
    InStepMap(
        anchors = anchors.filter { it.size == 3 }.map { InStepAnchor(it[0], it[1].toInt(), it[2]) },
        chapters = chapters,
        titles = titles.map { InStepTitle(it.seconds, it.title) },
    )

/** The same threshold as the server's Continue row. */
private const val FINISHED_PERCENT = 99.0

private fun finished(row: ProgressInfoDto?) = row != null && row.percent >= FINISHED_PERCENT

private fun newer(
    other: ProgressInfoDto,
    mine: ProgressInfoDto?,
) = mine == null || other.updatedAt > mine.updatedAt

/** The place of a saved position of an ebook. */
fun placeOfProgress(row: ProgressInfoDto?): InStepPlace? {
    val position = row?.let { BookPosition.fromJson(it.locator) } ?: return null
    return position.progression?.let { InStepPlace(position.href, it) }
}

/** For the reader: where listening got to, when that is worth offering to somebody at [here] (null: the start). */
fun InStepMap.readingOffer(
    here: InStepPlace?,
    ebook: ProgressInfoDto?,
    audio: ProgressInfoDto?,
): InStepOffer? {
    val there = audio?.positionS ?: return null
    if (finished(ebook) || finished(audio) || !newer(audio, ebook)) return null
    val place = placeAt(there) ?: return null
    val from = here?.let { secondsNear(it.href, it.progression) } ?: anchors.first().seconds
    if (!worthOffering(from, there)) return null
    return InStepOffer(there, titleAt(there), place)
}

/** For the player: where reading got to, when that is worth offering at [here] seconds. */
fun InStepMap.listeningOffer(
    here: Double,
    ebook: ProgressInfoDto?,
    audio: ProgressInfoDto?,
): InStepOffer? {
    val place = placeOfProgress(ebook) ?: return null
    if (ebook == null || finished(ebook) || finished(audio) || !newer(ebook, audio)) return null
    val there = secondsOf(place.href, place.progression) ?: return null
    if (!worthOffering(here, there)) return null
    return InStepOffer(there, titleAt(there))
}
