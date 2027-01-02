package app.moreader.ui.detail

import app.moreader.data.model.ItemKind
import app.moreader.data.model.ItemProgress
import app.moreader.data.model.ReadStatus
import app.moreader.data.model.WorkItem
import app.moreader.data.repo.toBookFormat
import app.moreader.data.sync.ReadDraft
import java.time.LocalDate
import java.time.format.DateTimeParseException
import kotlin.math.roundToInt

/*
 * What stands behind the buttons of the book page: which format "Read" opens and how it is labelled, what the gear
 * holds, what a tap on a star means. The same rules as the web client (`web/src/lib/bookPage.ts`). No UI here.
 */

/** Same threshold as the server's Continue row. */
const val FINISHED_PERCENT = 99.0

/** Audio, comics and the ebooks the reader opens. */
fun WorkItem.isOpenable(): Boolean = kind == ItemKind.Audio || kind == ItemKind.Comic || kind.toBookFormat() != null

/** One format of a book. [number] is set when the book has two of a kind. */
data class Format(
    val item: WorkItem,
    val progress: ItemProgress?,
    val number: Int? = null,
) {
    val audio: Boolean get() = item.kind == ItemKind.Audio
}

/** The order in which a format is offered when none was used yet. */
private val PREFERENCE = listOf(ItemKind.Epub, ItemKind.Pdf, ItemKind.Comic, ItemKind.Mobi, ItemKind.Fb2, ItemKind.Audio)

/** Every format of the book the app can open, in the order of preference. */
fun formatsOf(
    items: List<WorkItem>,
    progress: Map<Long, ItemProgress>,
): List<Format> {
    val sorted = items.filter { it.isOpenable() }.sortedWith(compareBy({ PREFERENCE.indexOf(it.kind) }, { it.id }))
    val count = sorted.groupingBy { it.kind }.eachCount()
    val seen = mutableMapOf<ItemKind, Int>()
    return sorted.map { item ->
        val n = (seen[item.kind] ?: 0) + 1
        seen[item.kind] = n
        Format(item, progress[item.id], n.takeIf { count.getValue(item.kind) > 1 })
    }
}

/** The format the main button opens: the one used last, else the first in order of preference; never a missing one. */
fun primaryFormat(formats: List<Format>): Format? {
    val usable = formats.filterNot { it.item.missing }
    return usable.filter { it.progress != null }.maxByOrNull { it.progress!!.updatedAt } ?: usable.firstOrNull()
}

/** What the main button and a tap on the cover open; without a reader only an audiobook can be opened. */
fun formatToOpen(
    formats: List<Format>,
    canRead: Boolean,
): Format? = primaryFormat(if (canRead) formats else formats.filter { it.audio })

/** The buttons of the book page: one to read and one to listen, each when the book has that and the app can open it. */
fun mainFormats(
    formats: List<Format>,
    canRead: Boolean,
): List<Format> = listOfNotNull(
    if (canRead) {
        primaryFormat(
            formats.filterNot {
                it.audio
            },
        )
    } else {
        null
    },
    primaryFormat(formats.filter { it.audio }),
)

/** "Read", "Listen", "Continue at 42%" or "Continue at 1:02:05"; of two buttons "Read · 42%" and "Listen · 1:02:05". */
sealed interface PrimaryLabel {
    data object Read : PrimaryLabel

    data object Listen : PrimaryLabel

    data class ContinuePercent(
        val percent: Int,
    ) : PrimaryLabel

    data class ContinueAt(
        val seconds: Double,
    ) : PrimaryLabel
}

fun primaryLabel(format: Format): PrimaryLabel {
    val progress = format.progress
    if (progress != null && progress.percent > 0 && progress.percent < FINISHED_PERCENT) {
        val seconds = progress.positionSeconds
        if (format.audio && seconds != null && seconds >= 1) return PrimaryLabel.ContinueAt(seconds)
        return PrimaryLabel.ContinuePercent(progress.percent.roundToInt())
    }
    return if (format.audio) PrimaryLabel.Listen else PrimaryLabel.Read
}

/** How far a format is, for the list of formats. */
sealed interface FormatProgress {
    data object Missing : FormatProgress

    data object NotStarted : FormatProgress

    data object Finished : FormatProgress

    data class Percent(
        val percent: Int,
    ) : FormatProgress

    data class Time(
        val seconds: Double,
        val percent: Int,
    ) : FormatProgress
}

fun formatProgress(format: Format): FormatProgress {
    val progress = format.progress
    return when {
        format.item.missing -> {
            FormatProgress.Missing
        }

        progress == null || progress.percent <= 0 -> {
            FormatProgress.NotStarted
        }

        progress.percent >= FINISHED_PERCENT -> {
            FormatProgress.Finished
        }

        format.audio && (progress.positionSeconds ?: 0.0) >= 1 -> {
            FormatProgress.Time(progress.positionSeconds!!, progress.percent.roundToInt())
        }

        else -> {
            FormatProgress.Percent(progress.percent.roundToInt())
        }
    }
}

// ---- the gear ----

enum class GearEntry {
    Folders,
    Hide,
    Unhide,
    WriteReview,
    EditReview,
    Notes,
    FileDetails,

    /** Search the providers and apply a result (ADR 0022). */
    Identify,

    /** Prepare the book for "Listen" in the ebook reader (ADR 0040, level 2). */
    FollowVoice,

    /** The admin tools live in the web client. */
    OpenInBrowser,

    /** Move files to the trash (ADR 0030); the last entry. */
    Delete,
}

/** The one menu of the book: what everyone may do ("Identify" with the permission), then what only an admin sees. */
data class GearSections(
    val mine: List<GearEntry>,
    val admin: List<GearEntry>,
)

fun gearSections(
    admin: Boolean,
    /** There is an account: folders, hiding, reviews and notes. */
    personal: Boolean,
    hidden: Boolean,
    hasReview: Boolean,
    identify: Boolean = false,
    delete: Boolean = false,
    /** With shelves (ADR 0036) they are on the page itself. */
    shelved: Boolean = false,
    followVoice: Boolean = false,
): GearSections {
    val mine =
        buildList {
            if (personal) {
                if (!shelved) add(GearEntry.Folders)
                add(if (hidden) GearEntry.Unhide else GearEntry.Hide)
                add(if (hasReview) GearEntry.EditReview else GearEntry.WriteReview)
                add(GearEntry.Notes)
            }
            add(GearEntry.FileDetails)
            if (identify) add(GearEntry.Identify)
        }
    val tools =
        buildList {
            if (followVoice) add(GearEntry.FollowVoice)
            if (admin) add(GearEntry.OpenInBrowser)
            if (delete) add(GearEntry.Delete)
        }
    return GearSections(mine, tools)
}

// ---- rating and review ----

enum class StarPick { Set, ConfirmClear }

/** A tap on [picked] half stars when the rating is [current] (null: none): the same rating again asks to clear it. */
fun starPick(
    current: Int?,
    picked: Int,
): StarPick = if (picked == current) StarPick.ConfirmClear else StarPick.Set

/** Is a review long enough to be folded away? */
fun isLongReview(body: String): Boolean = body.length > 220 || body.count { it == '\n' } > 2

// ---- the reading history ----

enum class ReadProblem { BadStart, FinishMissing, BadFinish, FinishBeforeStart }

private fun isDate(value: String) =
    try {
        LocalDate.parse(value)
        value.length == 10
    } catch (_: DateTimeParseException) {
        false
    }

/** Which dates a status has: none for "want", a start for "reading", both for "finished" and "abandoned". */
fun hasStart(status: ReadStatus) = status != ReadStatus.Want

fun hasFinish(status: ReadStatus) = status == ReadStatus.Finished || status == ReadStatus.Abandoned

/** What is wrong with a typed read, or null. */
fun readProblem(draft: ReadDraft): ReadProblem? {
    val start = draft.startedOn?.takeIf { hasStart(draft.status) }
    val finish = draft.finishedOn?.takeIf { hasFinish(draft.status) }
    return when {
        start != null && !isDate(start) -> ReadProblem.BadStart
        draft.status == ReadStatus.Finished && finish == null -> ReadProblem.FinishMissing
        finish != null && !isDate(finish) -> ReadProblem.BadFinish
        start != null && finish != null && finish < start -> ReadProblem.FinishBeforeStart
        else -> null
    }
}

/** The draft without the dates its status does not have. */
fun ReadDraft.tidied() =
    copy(
        startedOn = startedOn?.trim()?.takeIf { it.isNotEmpty() && hasStart(status) },
        finishedOn = finishedOn?.trim()?.takeIf { it.isNotEmpty() && hasFinish(status) },
    )
