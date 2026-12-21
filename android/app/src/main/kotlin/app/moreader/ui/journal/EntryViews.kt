package app.moreader.ui.journal

import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material3.Card
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.data.journal.Clipping
import app.moreader.data.journal.DatePrecision
import app.moreader.data.journal.JournalBook
import app.moreader.data.journal.JournalEntry
import app.moreader.data.model.ReadStatus
import app.moreader.ui.common.CoverAspect
import app.moreader.ui.common.CoverImage
import app.moreader.ui.common.ratingStars
import app.moreader.ui.detail.StarRating
import java.time.LocalDate
import java.time.Month
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import java.time.format.TextStyle
import java.util.Locale

/** "3 March 2026", or "March 2026" for a date known only to the month. */
internal fun formatDay(
    value: String,
    precision: DatePrecision,
    locale: Locale = Locale.getDefault(),
): String {
    val date = runCatching { LocalDate.parse(value.take(10)) }.getOrNull() ?: return value
    return if (precision == DatePrecision.Month) {
        date.month.getDisplayName(TextStyle.FULL_STANDALONE, locale) + " " + date.year
    } else {
        date.format(DateTimeFormatter.ofLocalizedDate(FormatStyle.MEDIUM).withLocale(locale))
    }
}

@Composable
private fun dates(entry: JournalEntry): String? {
    val read = entry.read ?: return null
    if (read.precision == DatePrecision.Unknown) return null
    val start = read.startedOn?.let { formatDay(it, read.precision) }
    val end = read.finishedOn?.let { formatDay(it, read.precision) }
    return when {
        start != null && end != null && start != end -> stringResource(R.string.journal_dates_range, start, end)
        end != null && read.status == ReadStatus.Abandoned -> stringResource(R.string.journal_dates_abandoned, end)
        end != null -> stringResource(R.string.journal_dates_finished, end)
        start != null -> stringResource(R.string.journal_dates_started, start)
        else -> null
    }
}

/** A read in the timeline: cover, dates, stars, the review and the clippings of the book. */
@Composable
internal fun EntryCard(
    entry: JournalEntry,
    expanded: Boolean,
    editing: Boolean,
    clippings: List<Clipping>,
    highlighted: Boolean,
    load: ClippingImageLoader,
    actions: JournalActions,
    modifier: Modifier = Modifier,
    readingNow: Boolean = false,
) {
    Card(
        modifier
            .fillMaxWidth()
            .testTag(JournalTags.entry(entry.key))
            .highlight(highlighted)
            .animateContentSize(),
    ) {
        Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                CoverImage(
                    entry.book.coverUrl,
                    entry.book.title,
                    // A book whose files are gone has no page to open.
                    Modifier.width(56.dp).aspectRatio(CoverAspect).clickable(enabled = !entry.book.gone) {
                        actions.onOpenBook(entry.workId)
                    },
                )
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    Text(entry.book.title, style = MaterialTheme.typography.titleSmall, maxLines = 2, overflow = TextOverflow.Ellipsis)
                    if (entry.book.authors.isNotEmpty()) {
                        Text(entry.book.authors, style = MaterialTheme.typography.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                    dates(entry)?.let {
                        Text(it, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                    }
                    if (entry.read?.status == ReadStatus.Abandoned) {
                        Text(stringResource(R.string.status_abandoned), style = MaterialTheme.typography.labelMedium)
                    }
                    entry.review?.ratingHalfStars?.let {
                        Text(ratingStars(it), color = MaterialTheme.colorScheme.primary, style = MaterialTheme.typography.titleSmall)
                    }
                    if (readingNow) {
                        entry.progress?.let { progress ->
                            LinearProgressIndicator(
                                progress = { (progress.percent / 100).toFloat().coerceIn(0f, 1f) },
                                modifier = Modifier.fillMaxWidth().padding(top = 4.dp),
                            )
                        }
                    }
                }
                if (entry.review != null && !editing) {
                    IconButton(
                        onClick = { actions.onEdit(Editing(entry.key, entry.workId, needsDate = entry.read == null)) },
                        modifier = Modifier.testTag(JournalTags.edit(entry.key)),
                    ) {
                        Icon(Icons.Filled.Edit, contentDescription = stringResource(R.string.journal_edit_review))
                    }
                }
            }
            if (editing) {
                ReviewEditor(
                    initialRating = entry.review?.ratingHalfStars,
                    initialBody = entry.review?.body.orEmpty(),
                    needsDate = entry.read == null,
                    hasReview = entry.hasReview,
                    onSave = { stars, body, readWhen -> actions.onSave(entry.workId, stars, body, readWhen) },
                    onDelete = { actions.onDeleteReview(entry.workId) },
                    onCancel = actions.onCancelEdit,
                )
            } else {
                val body = entry.review?.body.orEmpty()
                if (body.isNotBlank()) {
                    Text(
                        body,
                        Modifier.fillMaxWidth().clickable { actions.onToggle(entry.key) },
                        style = MaterialTheme.typography.bodyMedium,
                        maxLines = if (expanded) Int.MAX_VALUE else 3,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                Actions(entry, expanded, actions)
            }
            if (expanded && entry.clippings > 0) Strip(entry.key, clippings, load, actions)
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Actions(
    entry: JournalEntry,
    expanded: Boolean,
    actions: JournalActions,
) {
    val write = !entry.hasReview
    if (!write && entry.clippings == 0) return
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        if (write) {
            TextButton(
                onClick = { actions.onEdit(Editing(entry.key, entry.workId, needsDate = entry.read == null)) },
                modifier = Modifier.testTag(JournalTags.write(entry.key)),
            ) { Text(stringResource(R.string.journal_write_review)) }
        }
        if (entry.clippings > 0) {
            TextButton(onClick = { actions.onToggle(entry.key) }, modifier = Modifier.testTag(JournalTags.strip(entry.key))) {
                Text(stringResource(R.string.journal_clippings_count, entry.clippings) + if (expanded) " ▴" else " ▾")
            }
        }
    }
}

/** The clippings of a book, side by side under its entry. */
@Composable
private fun Strip(
    key: String,
    clippings: List<Clipping>,
    load: ClippingImageLoader,
    actions: JournalActions,
) {
    LazyRow(Modifier.testTag("${JournalTags.CLIPPINGS}-$key"), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        items(clippings, key = { it.id }) { clipping ->
            Card(
                Modifier
                    .width(200.dp)
                    .testTag(JournalTags.clipping(clipping.id))
                    .clickable(enabled = clipping.itemId != null) { actions.onOpenClipping(clipping) },
            ) {
                Column(Modifier.padding(10.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    ClippingBody(clipping, load, maxLines = 4)
                }
            }
        }
    }
}

private enum class When { Month, Unknown, Keep }

/** Stars and text, and for a book with no read yet "When did you read it?". */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun ReviewEditor(
    initialRating: Int?,
    initialBody: String,
    needsDate: Boolean,
    hasReview: Boolean,
    onSave: (halfStars: Int?, body: String, readWhen: ReadWhen?) -> Unit,
    onDelete: () -> Unit,
    onCancel: () -> Unit,
    modifier: Modifier = Modifier,
    today: LocalDate = LocalDate.now(),
) {
    var rating by rememberSaveable { mutableStateOf(initialRating) }
    var body by rememberSaveable { mutableStateOf(initialBody) }
    // A review that exists already can stay without a read; a new one asks when.
    var whenRead by rememberSaveable { mutableStateOf(if (hasReview) When.Keep else When.Month) }
    var month by rememberSaveable { mutableIntStateOf(today.monthValue) }
    var year by rememberSaveable { mutableIntStateOf(today.year) }
    Column(modifier.fillMaxWidth().testTag(JournalTags.EDITOR), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        StarRating(rating, { rating = it })
        OutlinedTextField(
            value = body,
            onValueChange = { body = it },
            label = { Text(stringResource(R.string.journal_review_label)) },
            minLines = 3,
            modifier = Modifier.fillMaxWidth().testTag(JournalTags.EDITOR_BODY),
        )
        if (needsDate) {
            Text(stringResource(R.string.journal_when), style = MaterialTheme.typography.titleSmall)
            Choice(whenRead == When.Month, stringResource(R.string.journal_when_month), JournalTags.WHEN_MONTH) { whenRead = When.Month }
            if (whenRead == When.Month) {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    val months = (1..12).map { it to Month.of(it).getDisplayName(TextStyle.FULL_STANDALONE, Locale.getDefault()) }
                    Dropdown(stringResource(R.string.journal_month), months[month - 1].second, months) { month = it }
                    Dropdown(
                        stringResource(R.string.journal_year),
                        year.toString(),
                        (today.year downTo today.year - 80).map { it to it.toString() },
                    ) { year = it }
                }
            }
            Choice(whenRead == When.Unknown, stringResource(R.string.journal_when_unknown), JournalTags.WHEN_UNKNOWN) {
                whenRead = When.Unknown
            }
            if (hasReview) {
                Choice(whenRead == When.Keep, stringResource(R.string.journal_when_keep), "journal-when-keep") { whenRead = When.Keep }
            }
        }
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedButton(
                onClick = {
                    val readWhen =
                        when {
                            !needsDate || whenRead == When.Keep -> null

                            whenRead == When.Unknown -> ReadWhen(null, null)

                            // A month that has not come yet is this one.
                            else -> ReadWhen(year, if (year == today.year) minOf(month, today.monthValue) else month)
                        }
                    onSave(rating, body, readWhen)
                },
                enabled = rating != null || body.isNotBlank(),
                modifier = Modifier.testTag(JournalTags.SAVE),
            ) { Text(stringResource(R.string.player_save)) }
            TextButton(onClick = onCancel) { Text(stringResource(R.string.cancel)) }
            if (hasReview) TextButton(onClick = onDelete) { Text(stringResource(R.string.journal_delete_review)) }
        }
    }
}

@Composable
private fun Choice(
    selected: Boolean,
    label: String,
    tag: String,
    onClick: () -> Unit,
) {
    Row(Modifier.fillMaxWidth().clickable(onClick = onClick).testTag(tag), verticalAlignment = Alignment.CenterVertically) {
        RadioButton(selected = selected, onClick = null)
        Text(label, Modifier.padding(start = 8.dp, top = 8.dp, bottom = 8.dp))
    }
}

@Composable
private fun Dropdown(
    label: String,
    value: String,
    options: List<Pair<Int, String>>,
    onSelect: (Int) -> Unit,
) {
    var open by remember { mutableStateOf(false) }
    Box {
        OutlinedButton(onClick = { open = true }) { Text("$label: $value ▾") }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            options.forEach { (option, name) ->
                DropdownMenuItem(text = { Text(name) }, onClick = {
                    open = false
                    onSelect(option)
                })
            }
        }
    }
}

/** The editor of a book that has no entry yet (never read, "Write a review" on its page). */
@Composable
internal fun NewEntryEditor(
    book: JournalBook?,
    actions: JournalActions,
    workId: Long,
    modifier: Modifier = Modifier,
) {
    Card(modifier.fillMaxWidth()) {
        Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            if (book != null) Text(book.title, style = MaterialTheme.typography.titleMedium)
            ReviewEditor(
                initialRating = null,
                initialBody = "",
                needsDate = true,
                hasReview = false,
                onSave = { stars, body, readWhen -> actions.onSave(workId, stars, body, readWhen) },
                onDelete = {},
                onCancel = actions.onCancelEdit,
            )
        }
    }
}
