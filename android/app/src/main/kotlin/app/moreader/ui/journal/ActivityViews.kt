package app.moreader.ui.journal

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.data.api.ActivityDayDto
import app.moreader.data.api.ActivityInfoDto
import app.moreader.data.api.StatsInfoDto
import app.moreader.data.journal.busiestMonth
import app.moreader.data.journal.calendarLevel
import app.moreader.data.journal.calendarMonths
import app.moreader.data.journal.hasYearCard
import app.moreader.ui.common.durationText
import app.moreader.ui.common.formatNumber
import app.moreader.ui.common.genreName
import java.time.LocalDate
import java.time.Month
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import java.time.format.TextStyle
import kotlin.math.roundToInt

@Composable
private fun spent(seconds: Long): String =
    if (seconds > 0) durationText(seconds.toDouble()) else stringResource(R.string.time_minutes, "0")

/** What TalkBack and the line under the calendar say of a day. */
@Composable
private fun describe(
    date: LocalDate,
    day: ActivityDayDto?,
): String {
    val locale = LocalConfiguration.current.locales[0]
    val text = date.format(DateTimeFormatter.ofLocalizedDate(FormatStyle.LONG).withLocale(locale))
    return if (day == null) {
        stringResource(R.string.stats_day_nothing, text)
    } else {
        stringResource(R.string.stats_day_summary, text, spent(day.readS), spent(day.listenedS))
    }
}

/** The days of the year, read and listened together, and the streak. Only days with something can be chosen. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun YearCalendar(activity: ActivityInfoDto) {
    val year = activity.year.toInt()
    val days = activity.days.associateBy { it.date }
    var chosen by rememberSaveable(year) { mutableStateOf<String?>(null) }
    val locale = LocalConfiguration.current.locales[0]
    val streak = activity.currentStreak.toInt()
    Column(Modifier.testTag(JournalTags.CALENDAR), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(stringResource(R.string.stats_calendar_title, year.toString()), style = MaterialTheme.typography.labelLarge)
        Text(stringResource(R.string.stats_calendar_hint), style = MaterialTheme.typography.bodySmall)
        Text(pluralStringResource(R.plurals.stats_current_streak, streak, streak), style = MaterialTheme.typography.bodyMedium)
        FlowRow(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            calendarMonths(year).forEach { month ->
                Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    Text(
                        Month.of(month.month).getDisplayName(TextStyle.SHORT_STANDALONE, locale),
                        style = MaterialTheme.typography.labelSmall,
                    )
                    val cells = List<LocalDate?>(month.blank) { null } + month.days
                    cells.chunked(7).forEach { week ->
                        Row(horizontalArrangement = Arrangement.spacedBy(2.dp)) {
                            week.forEach { date -> DayCell(date, date?.let { days[it.toString()] }, chosen) { chosen = it } }
                        }
                    }
                }
            }
        }
        chosen?.let { key ->
            Text(
                describe(LocalDate.parse(key), days[key]),
                Modifier.semantics { liveRegion = LiveRegionMode.Polite },
                style = MaterialTheme.typography.bodySmall,
            )
        }
    }
}

private val CELL = 18.dp
private val LEVELS = floatArrayOf(0f, 0.3f, 0.5f, 0.75f, 1f)

@Composable
private fun DayCell(
    date: LocalDate?,
    day: ActivityDayDto?,
    chosen: String?,
    onPick: (String) -> Unit,
) {
    if (date == null) {
        Box(Modifier.size(CELL))
        return
    }
    val colors = MaterialTheme.colorScheme
    val level = calendarLevel(day?.let { it.readS + it.listenedS } ?: 0)
    val fill = if (level == 0) colors.surfaceVariant else lerp(colors.surface, colors.primary, LEVELS[level])
    var cell = Modifier.size(CELL).background(fill, RoundedCornerShape(3.dp))
    if (day != null) {
        val spoken = describe(date, day)
        if (chosen == day.date) cell = cell.border(2.dp, colors.onSurface, RoundedCornerShape(3.dp))
        cell = cell.clickable { onPick(day.date) }.semantics { contentDescription = spoken }
    }
    Box(cell)
}

/** "Your year": shown for past years, and from December on for the current one. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun YourYear(
    stats: StatsInfoDto,
    activity: ActivityInfoDto,
    today: LocalDate = LocalDate.now(),
) {
    val year = stats.year.toInt()
    val picked = stats.selected
    if (!hasYearCard(year, today) || (picked.booksFinished == 0L && activity.days.isEmpty())) return
    val locale = LocalConfiguration.current.locales[0]
    val hours = ((picked.hoursRead ?: 0.0) + picked.hoursListened).roundToInt()
    val longest = activity.longestStreak.toInt()
    val busiest = busiestMonth(perMonth(stats.months))
    val best = picked.bestRated.firstOrNull()
    Column(Modifier.testTag(JournalTags.YOUR_YEAR), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(stringResource(R.string.stats_your_year, year.toString()), style = MaterialTheme.typography.titleMedium)
        FlowRow(horizontalArrangement = Arrangement.spacedBy(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Fact(stringResource(R.string.stats_year_books), picked.booksFinished.toString())
            Fact(stringResource(R.string.stats_year_hours), hours.toString())
            Fact(stringResource(R.string.stats_year_pages), picked.pagesRead.toString())
            Fact(stringResource(R.string.stats_longest_streak), pluralStringResource(R.plurals.stats_days, longest, longest))
            if (best != null) {
                Fact(
                    stringResource(R.string.stats_year_best_rated),
                    "${best.title} · ${formatNumber(best.ratingHalfStars / 2.0)} ★",
                )
            }
            picked.topAuthors.firstOrNull()?.let { Fact(stringResource(R.string.stats_year_author), it.name) }
            picked.genres.firstOrNull()?.let { Fact(stringResource(R.string.stats_year_genre), genreName(it.slug)) }
            busiest?.let {
                Fact(stringResource(R.string.stats_year_month), Month.of(it).getDisplayName(TextStyle.FULL_STANDALONE, locale))
            }
        }
    }
}

@Composable
private fun Fact(
    label: String,
    value: String,
) {
    Column(Modifier.semantics(mergeDescendants = true) {}) {
        Text(label, style = MaterialTheme.typography.labelSmall)
        Text(value, style = MaterialTheme.typography.titleMedium)
    }
}
