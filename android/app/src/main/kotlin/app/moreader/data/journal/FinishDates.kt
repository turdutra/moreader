package app.moreader.data.journal

import java.time.LocalDate
import java.time.YearMonth

/*
 * The dates a Journal card shows and edits, as the web client does (`web/src/lib/journal/finish.ts`). No Android, no IO.
 */

enum class FinishMode { Day, Month, Unknown }

/** What the sheet holds: [date] for a day, [month] for a month and year. */
data class FinishForm(
    val mode: FinishMode,
    val date: LocalDate,
    val month: YearMonth,
    val started: LocalDate?,
) {
    /** The day the read is stored as finished on; null when the user does not remember. */
    val finishedOn: LocalDate?
        get() =
            when (mode) {
                FinishMode.Day -> date
                FinishMode.Month -> month.atDay(1)
                FinishMode.Unknown -> null
            }

    /** A start after the end (for a month: after that month). */
    val startsAfterEnd: Boolean
        get() =
            when {
                started == null -> false
                mode == FinishMode.Day -> started > date
                mode == FinishMode.Month -> YearMonth.from(started) > month
                else -> false
            }
}

private fun day(value: String?): LocalDate? = value?.let { runCatching { LocalDate.parse(it.take(10)) }.getOrNull() }

/** The sheet for [read]; null: a review without a read. */
fun finishForm(
    read: JournalRead?,
    today: LocalDate,
): FinishForm {
    val end = day(read?.finishedOn)
    val mode =
        when (read?.precision) {
            DatePrecision.Month -> FinishMode.Month
            DatePrecision.Unknown -> FinishMode.Unknown
            else -> FinishMode.Day
        }
    return FinishForm(mode, end ?: today, YearMonth.from(end ?: today), day(read?.startedOn))
}
