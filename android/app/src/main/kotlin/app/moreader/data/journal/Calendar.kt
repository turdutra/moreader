package app.moreader.data.journal

import java.time.LocalDate
import java.time.YearMonth

/** One month of the calendar of days read and listened. Weeks start on Sunday. The same rules as the web. */
data class CalendarMonth(
    val month: Int,
    /** Empty cells before the first day. */
    val blank: Int,
    val days: List<LocalDate>,
)

fun calendarMonths(year: Int): List<CalendarMonth> =
    (1..12).map { month ->
        val days = (1..YearMonth.of(year, month).lengthOfMonth()).map { LocalDate.of(year, month, it) }
        CalendarMonth(month, days.first().dayOfWeek.value % 7, days)
    }

/** The step of the colour scale: 0 nothing, then under 15 min, 1 h, 2 h, and more. */
fun calendarLevel(seconds: Long): Int =
    when {
        seconds <= 0 -> 0
        seconds < 15 * 60 -> 1
        seconds < 60 * 60 -> 2
        seconds < 2 * 60 * 60 -> 3
        else -> 4
    }

/** "Your year" is there for past years, and for the current one from December on. */
fun hasYearCard(
    year: Int,
    today: LocalDate,
): Boolean = year < today.year || (year == today.year && today.monthValue == 12)

/** The month (1 to 12) with the most finished books, null without any. The first of equals. */
fun busiestMonth(counts: List<Int>): Int? {
    val most = counts.maxOrNull() ?: 0
    return if (most > 0) counts.indexOf(most) + 1 else null
}
