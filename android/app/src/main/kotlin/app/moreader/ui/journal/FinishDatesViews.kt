package app.moreader.ui.journal

import android.text.format.DateFormat
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.DatePicker
import androidx.compose.material3.DatePickerDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.RadioButton
import androidx.compose.material3.SelectableDates
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberDatePickerState
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.data.journal.DatePrecision
import app.moreader.data.journal.FinishForm
import app.moreader.data.journal.FinishMode
import app.moreader.data.journal.JournalEntry
import app.moreader.data.model.ReadStatus
import java.time.Instant
import java.time.LocalDate
import java.time.Month
import java.time.YearMonth
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import java.time.format.TextStyle
import java.util.Locale

/** The date line of a card: what it says, and whether a tap edits it. */
internal data class DateLine(
    val text: String,
    val editable: Boolean,
    /** Asks for a date that is not there. */
    val missing: Boolean = false,
)

private fun day(value: String?): LocalDate? = value?.let { runCatching { LocalDate.parse(it.take(10)) }.getOrNull() }

private fun medium(
    date: LocalDate,
    locale: Locale,
): String = date.format(DateTimeFormatter.ofLocalizedDate(FormatStyle.MEDIUM).withLocale(locale))

/** A start in the year of the end needs no year of its own. */
private fun startText(
    start: LocalDate,
    end: LocalDate,
    locale: Locale,
): String =
    if (start.year != end.year) {
        medium(start, locale)
    } else {
        start.format(DateTimeFormatter.ofPattern(DateFormat.getBestDateTimePattern(locale, "dMMM"), locale))
    }

@Composable
internal fun dateLine(
    entry: JournalEntry,
    readingNow: Boolean,
): DateLine? {
    val locale = LocalConfiguration.current.locales[0]
    val read = entry.read
    if (read == null) {
        // A review without a read asks when it was; a book here only for its clippings says when the last was made.
        if (entry.review != null) {
            return DateLine(stringResource(R.string.journal_add_finish_date), !entry.book.gone, missing = true)
                .takeUnless { entry.book.gone }
        }
        val date = entry.date ?: return null
        return DateLine(stringResource(R.string.journal_dates_clipped, medium(date, locale)), editable = false)
    }
    val start = day(read.startedOn)
    val end = day(read.finishedOn).takeIf { read.precision != DatePrecision.Unknown }
    if (readingNow || read.status == ReadStatus.Reading) {
        return start?.let { DateLine(stringResource(R.string.journal_dates_started, medium(it, locale)), editable = false) }
    }
    if (read.status == ReadStatus.Abandoned) {
        val text =
            when {
                end != null && start != null -> {
                    stringResource(R.string.journal_abandoned_started, medium(end, locale), startText(start, end, locale))
                }

                end != null -> {
                    stringResource(R.string.journal_abandoned_on, medium(end, locale))
                }

                start != null -> {
                    stringResource(R.string.journal_dates_started, medium(start, locale))
                }

                else -> {
                    stringResource(R.string.status_abandoned)
                }
            }
        return DateLine(text, editable = true)
    }
    if (end == null) return DateLine(stringResource(R.string.journal_add_finish_date), editable = true, missing = true)
    val started = start?.let { startText(it, end, locale) }
    val text =
        if (read.precision == DatePrecision.Month) {
            val month = end.month.getDisplayName(TextStyle.FULL_STANDALONE, locale) + " " + end.year
            if (started == null) {
                stringResource(R.string.journal_finished_in, month)
            } else {
                stringResource(R.string.journal_finished_in_started, month, started)
            }
        } else {
            if (started == null) {
                stringResource(R.string.journal_finished_on, medium(end, locale))
            } else {
                stringResource(R.string.journal_finished_started, medium(end, locale), started)
            }
        }
    return DateLine(text, editable = true)
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun FinishDatesSheet(
    initial: FinishForm,
    onSave: (FinishForm) -> Unit,
    onDismiss: () -> Unit,
) {
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)) {
        FinishDatesContent(initial, onSave)
    }
}

/** When the book was finished (a day, a month, or not remembered) and, if wanted, when it was started. */
@Composable
internal fun FinishDatesContent(
    initial: FinishForm,
    onSave: (FinishForm) -> Unit,
    modifier: Modifier = Modifier,
    today: LocalDate = LocalDate.now(),
) {
    var form by remember { mutableStateOf(initial) }
    var picking by remember { mutableStateOf<Picking?>(null) }
    val locale = LocalConfiguration.current.locales[0]
    Column(
        modifier
            .fillMaxWidth()
            .verticalScroll(rememberScrollState())
            .padding(16.dp)
            .testTag(JournalTags.DATES_SHEET),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text(stringResource(R.string.finish_finished_on_label), style = MaterialTheme.typography.titleMedium)
        Mode(FinishMode.Day, R.string.finish_exact_date, form.mode) { form = form.copy(mode = it) }
        if (form.mode == FinishMode.Day) {
            OutlinedButton(onClick = { picking = Picking.Finished }) { Text(medium(form.date, locale)) }
        }
        Mode(FinishMode.Month, R.string.finish_month_and_year, form.mode) { form = form.copy(mode = it) }
        if (form.mode == FinishMode.Month) {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                val months = (1..12).map { it to Month.of(it).getDisplayName(TextStyle.FULL_STANDALONE, locale) }

                // A month that has not come yet is this one.
                fun set(
                    year: Int,
                    month: Int,
                ) {
                    form = form.copy(month = minOf(YearMonth.of(year, month), YearMonth.from(today)))
                }
                Dropdown(stringResource(R.string.journal_month), months[form.month.monthValue - 1].second, months) {
                    set(form.month.year, it)
                }
                Dropdown(
                    stringResource(R.string.journal_year),
                    form.month.year.toString(),
                    (today.year downTo today.year - 80).map { it to it.toString() },
                ) { set(it, form.month.monthValue) }
            }
        }
        Mode(FinishMode.Unknown, R.string.finish_dont_remember, form.mode) { form = form.copy(mode = it) }
        if (form.mode != FinishMode.Unknown) {
            Text(stringResource(R.string.finish_started_on_label), style = MaterialTheme.typography.titleSmall)
            Row(verticalAlignment = Alignment.CenterVertically) {
                val started = form.started
                OutlinedButton(onClick = { picking = Picking.Started }, modifier = Modifier.testTag(JournalTags.DATES_STARTED)) {
                    Text(started?.let { medium(it, locale) } ?: "—")
                }
                if (started != null) {
                    TextButton(onClick = { form = form.copy(started = null) }) { Text(stringResource(R.string.filter_clear)) }
                }
            }
        }
        if (form.startsAfterEnd) {
            Text(stringResource(R.string.history_finish_before_start), color = MaterialTheme.colorScheme.error)
        }
        Button(onClick = { onSave(form) }, enabled = !form.startsAfterEnd, modifier = Modifier.testTag(JournalTags.DATES_SAVE)) {
            Text(stringResource(R.string.player_save))
        }
    }
    picking?.let { which ->
        val current = if (which == Picking.Finished) form.date else form.started ?: form.finishedOn ?: today
        PickDate(current, today, onDismiss = { picking = null }) {
            form = if (which == Picking.Finished) form.copy(date = it) else form.copy(started = it)
            picking = null
        }
    }
}

private enum class Picking { Finished, Started }

@Composable
private fun Mode(
    mode: FinishMode,
    label: Int,
    selected: FinishMode,
    onSelect: (FinishMode) -> Unit,
) {
    Row(
        Modifier.fillMaxWidth().clickable { onSelect(mode) }.testTag(JournalTags.mode(mode)),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        RadioButton(selected = selected == mode, onClick = null)
        Text(stringResource(label), Modifier.padding(start = 8.dp, top = 8.dp, bottom = 8.dp))
    }
}

private fun millis(date: LocalDate): Long = date.atStartOfDay(ZoneOffset.UTC).toInstant().toEpochMilli()

/** A day up to today. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun PickDate(
    current: LocalDate,
    today: LocalDate,
    onDismiss: () -> Unit,
    onPick: (LocalDate) -> Unit,
) {
    val state =
        rememberDatePickerState(
            initialSelectedDateMillis = millis(current),
            selectableDates =
                object : SelectableDates {
                    override fun isSelectableDate(utcTimeMillis: Long) = utcTimeMillis <= millis(today)

                    override fun isSelectableYear(year: Int) = year <= today.year
                },
        )
    DatePickerDialog(
        onDismissRequest = onDismiss,
        confirmButton = {
            TextButton(
                onClick = {
                    state.selectedDateMillis?.let { onPick(Instant.ofEpochMilli(it).atZone(ZoneOffset.UTC).toLocalDate()) }
                },
            ) { Text(stringResource(R.string.player_save)) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.cancel)) } },
    ) {
        DatePicker(state)
    }
}
