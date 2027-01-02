package app.moreader.ui.journal

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Card
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.data.api.ActivityInfoDto
import app.moreader.data.api.GenreBooksDto
import app.moreader.data.api.JournalSummaryDto
import app.moreader.data.api.MonthCountDto
import app.moreader.data.api.StatsInfoDto
import app.moreader.ui.common.formatNumber
import app.moreader.ui.common.genreName
import java.text.DecimalFormat
import java.time.Month
import java.time.format.TextStyle
import kotlin.math.roundToInt

private fun hours(value: Double): String = formatNumber((value * 10).roundToInt() / 10.0)

/** Books finished per month, January to December. */
internal fun perMonth(months: List<MonthCountDto>): List<Int> =
    (1L..12L).map { m -> months.filter { it.month == m }.sumOf { (it.ebook + it.audiobook + it.unknown).toInt() } }

/** The year at a glance; a tap opens the charts in place. */
@Composable
internal fun StatsStrip(
    year: Int,
    summary: JournalSummaryDto?,
    stats: StatsInfoDto?,
    expanded: Boolean,
    actions: JournalActions,
    modifier: Modifier = Modifier,
    /** Distinct books finished in [year]: what the goal counts. */
    finished: Int = 0,
    /** The days of [year]; null from an older server or before it answered. */
    activity: ActivityInfoDto? = null,
) {
    var goalDialog by rememberSaveable { mutableStateOf(false) }
    val expandLabel = stringResource(if (expanded) R.string.stats_collapse else R.string.stats_expand)
    Card(modifier.fillMaxWidth().testTag(JournalTags.STATS).clickable(onClickLabel = expandLabel) { actions.onToggleStats() }) {
        Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(year.toString() + if (expanded) "  ▴" else "  ▾", style = MaterialTheme.typography.titleSmall)
            Row(Modifier.fillMaxWidth()) {
                Stat(summary?.booksFinished?.toString(), stringResource(R.string.stats_books), Modifier.weight(1f))
                Stat(summary?.hoursRead?.let(::hours), stringResource(R.string.stats_hours_read), Modifier.weight(1f))
                Stat(summary?.hoursListened?.let(::hours), stringResource(R.string.stats_hours), Modifier.weight(1f))
                Stat(summary?.pagesRead?.toString(), stringResource(R.string.stats_pages), Modifier.weight(1f))
                Stat(
                    summary?.averageRating?.let { DecimalFormat("0.#").format(it / 2) },
                    stringResource(R.string.stats_rating),
                    Modifier.weight(1f),
                )
            }
            // The goal shows on the closed card too, or nobody would find it.
            val goal = summary?.goal?.takeIf { it > 0 }
            if (goal != null) {
                val editLabel = stringResource(R.string.stats_edit_goal)
                Column(
                    Modifier
                        .fillMaxWidth()
                        .testTag(JournalTags.GOAL_LINE)
                        .clickable(onClickLabel = editLabel) { goalDialog = true }
                        .padding(vertical = 4.dp),
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    LinearProgressIndicator(
                        progress = { (finished.toFloat() / goal).coerceIn(0f, 1f) },
                        modifier = Modifier.fillMaxWidth().testTag(JournalTags.GOAL),
                    )
                    Text(
                        stringResource(R.string.stats_goal, finished, goal.toInt()),
                        style = MaterialTheme.typography.labelMedium,
                    )
                }
            } else {
                TextButton(onClick = { goalDialog = true }, modifier = Modifier.testTag(JournalTags.SET_GOAL)) {
                    Text(stringResource(R.string.stats_set_goal))
                }
            }
            if (expanded) {
                if (stats == null) {
                    Text(stringResource(R.string.stats_offline), style = MaterialTheme.typography.bodySmall)
                } else {
                    activity?.let {
                        YearCalendar(it)
                        YourYear(stats, it)
                    }
                    Chart(perMonth(stats.months))
                    Genres(stats.selected.genres)
                    Text(
                        stringResource(
                            R.string.stats_all_time,
                            stats.allTime.booksFinished.toInt(),
                            hours(stats.allTime.hoursListened),
                            stats.allTime.pagesRead.toInt(),
                        ),
                        style = MaterialTheme.typography.bodySmall,
                    )
                }
            }
        }
    }
    if (goalDialog) {
        GoalDialog(
            initial = summary?.goal?.toInt(),
            onSet = {
                actions.onGoal(year, it)
                goalDialog = false
            },
            onDismiss = { goalDialog = false },
        )
    }
}

@Composable
private fun Stat(
    value: String?,
    label: String,
    modifier: Modifier,
) {
    Column(modifier, horizontalAlignment = Alignment.CenterHorizontally) {
        Text(value ?: "—", style = MaterialTheme.typography.titleLarge)
        Text(label, style = MaterialTheme.typography.labelSmall, textAlign = TextAlign.Center)
    }
}

/** One bar per month, with the count above it: a single series, so the title names it and no legend is needed. */
@Composable
private fun Chart(counts: List<Int>) {
    val title = stringResource(R.string.stats_by_month)
    val top = (counts.maxOrNull() ?: 0).coerceAtLeast(1)
    val locale = LocalConfiguration.current.locales[0]
    Text(title, style = MaterialTheme.typography.labelLarge)
    Row(Modifier.fillMaxWidth().height(120.dp).testTag(JournalTags.CHART), horizontalArrangement = Arrangement.spacedBy(2.dp)) {
        counts.forEachIndexed { index, count ->
            val month = Month.of(index + 1)
            val spoken = "${month.getDisplayName(TextStyle.FULL_STANDALONE, locale)}: $count"
            Column(
                Modifier.weight(1f).fillMaxHeight().semantics(mergeDescendants = true) { contentDescription = spoken },
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.Bottom,
            ) {
                if (count > 0) Text(count.toString(), style = MaterialTheme.typography.labelSmall)
                Box(
                    Modifier
                        .fillMaxWidth()
                        .height((80 * count / top).dp)
                        .background(MaterialTheme.colorScheme.primary, RoundedCornerShape(topStart = 4.dp, topEnd = 4.dp)),
                )
                Text(month.getDisplayName(TextStyle.NARROW_STANDALONE, locale), style = MaterialTheme.typography.labelSmall)
            }
        }
    }
}

private const val GENRES_SHOWN = 8

/** The year's books per genre, as bars on one scale. */
@Composable
private fun Genres(genres: List<GenreBooksDto>) {
    if (genres.isEmpty()) return
    val top = genres.maxOf { it.books }.coerceAtLeast(1)
    Text(stringResource(R.string.stats_by_genre), style = MaterialTheme.typography.labelLarge)
    Column(Modifier.testTag(JournalTags.GENRES), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        genres.take(GENRES_SHOWN).forEach { genre ->
            Column {
                Row {
                    Text(genreName(genre.slug), Modifier.weight(1f), style = MaterialTheme.typography.bodySmall)
                    Text(genre.books.toString(), style = MaterialTheme.typography.bodySmall)
                }
                LinearProgressIndicator(
                    progress = { genre.books.toFloat() / top },
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        }
    }
}

@Composable
private fun GoalDialog(
    initial: Int?,
    onSet: (Int?) -> Unit,
    onDismiss: () -> Unit,
) {
    var text by remember { mutableStateOf(initial?.toString().orEmpty()) }
    val books = text.toIntOrNull()?.takeIf { it in 1..10_000 }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(if (initial == null) R.string.stats_set_goal else R.string.stats_edit_goal)) },
        text = {
            OutlinedTextField(
                value = text,
                onValueChange = { text = it.filter(Char::isDigit).take(5) },
                label = { Text(stringResource(R.string.stats_goal_books)) },
                singleLine = true,
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                modifier = Modifier.testTag("journal-goal-input"),
            )
        },
        confirmButton = {
            TextButton(onClick = { onSet(books) }, enabled = books != null, modifier = Modifier.testTag("journal-goal-save")) {
                Text(stringResource(R.string.player_save))
            }
        },
        dismissButton = {
            if (initial != null) {
                TextButton(onClick = { onSet(null) }) { Text(stringResource(R.string.stats_goal_remove)) }
            } else {
                TextButton(onClick = onDismiss) { Text(stringResource(R.string.cancel)) }
            }
        },
    )
}
