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
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material3.AlertDialog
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
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.data.journal.Clipping
import app.moreader.data.journal.DatePrecision
import app.moreader.data.journal.JournalBook
import app.moreader.data.journal.JournalEntry
import app.moreader.data.journal.ReviewDraft
import app.moreader.data.journal.WhenRead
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
    locale: Locale,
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
    val locale = LocalConfiguration.current.locales[0]
    val start = read.startedOn?.let { formatDay(it, read.precision, locale) }
    val end = read.finishedOn?.let { formatDay(it, read.precision, locale) }
    return when {
        start != null && end != null && start != end -> stringResource(R.string.journal_dates_range, start, end)
        end != null && read.status == ReadStatus.Abandoned -> stringResource(R.string.journal_dates_abandoned, end)
        end != null -> stringResource(R.string.journal_dates_finished, end)
        start != null -> stringResource(R.string.journal_dates_started, start)
        else -> null
    }
}

/** A book in the timeline: cover, dates, stars, the review and the row that opens its clippings. */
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
    /** Set on the entry being edited, once its draft was read. */
    editor: EditorState? = null,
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
                    (dates(entry) ?: clippedOn(entry))?.let {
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
                if (editor != null) {
                    ReviewEditor(
                        state = editor,
                        needsDate = entry.read == null,
                        onDraft = actions.onDraft,
                        onSave = { stars, body, readWhen -> actions.onSave(entry.workId, stars, body, readWhen) },
                        onDelete = { actions.onDeleteReview(entry.workId) },
                        onCancel = actions.onCancelEdit,
                    )
                }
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
                Actions(entry, actions)
            }
            entry.matched?.let { id ->
                clippings.firstOrNull { it.id == id }?.let { MatchedClipping(entry, it, actions) }
            }
            if (entry.clippings > 0) ClippingsRow(entry, clippings, load, actions)
        }
    }
}

@Composable
private fun Actions(
    entry: JournalEntry,
    actions: JournalActions,
) {
    if (entry.hasReview) return
    TextButton(
        onClick = { actions.onEdit(Editing(entry.key, entry.workId, needsDate = entry.read == null)) },
        modifier = Modifier.testTag(JournalTags.write(entry.key)),
    ) { Text(stringResource(R.string.journal_write_review)) }
}

/** The date of a book that is here only for its clippings: that of the newest. */
@Composable
private fun clippedOn(entry: JournalEntry): String? {
    val date = entry.date?.takeIf { entry.read == null } ?: return null
    val locale = LocalConfiguration.current.locales[0]
    return stringResource(R.string.journal_dates_clipped, formatDay(date.toString(), DatePrecision.Day, locale))
}

/** The clipping a search found its words in; a tap shows it among the book's. */
@Composable
private fun MatchedClipping(
    entry: JournalEntry,
    clipping: Clipping,
    actions: JournalActions,
) {
    val words = listOfNotNull(clipping.quote, clipping.note).joinToString(" · ")
    Text(
        stringResource(R.string.journal_matched_clipping, words),
        Modifier
            .fillMaxWidth()
            .testTag(JournalTags.matched(entry.key))
            .clickable { actions.onOpenClippings(entry.workId, clipping.id) },
        style = MaterialTheme.typography.bodySmall,
        color = MaterialTheme.colorScheme.primary,
        maxLines = 3,
        overflow = TextOverflow.Ellipsis,
    )
}

/** "12 clippings" with up to three small previews; a tap opens that book's clippings. */
@Composable
private fun ClippingsRow(
    entry: JournalEntry,
    clippings: List<Clipping>,
    load: ClippingImageLoader,
    actions: JournalActions,
) {
    Row(
        Modifier
            .fillMaxWidth()
            .testTag(JournalTags.clippingsRow(entry.key))
            .clickable { actions.onOpenClippings(entry.workId, null) },
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text(
            pluralStringResource(R.plurals.clippings_count, entry.clippings, entry.clippings),
            Modifier.weight(1f),
            style = MaterialTheme.typography.labelLarge,
            color = MaterialTheme.colorScheme.primary,
        )
        clippings.take(PREVIEWS).forEach { ClippingPreview(it, load) }
    }
}

private const val PREVIEWS = 3

/** What the editor starts from, and what it reports as it is typed into. */
internal class EditorState(
    val draft: ReviewDraft?,
    /** The stored review, when nothing was typed yet. */
    val rating: Int?,
    val body: String,
    val hasReview: Boolean,
    val saveFailed: Boolean,
)

/**
 * Stars and text, and for a book with no read yet "When did you read it?". The text lives with the caller (and in
 * Room), so it survives the editor being rebuilt.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun ReviewEditor(
    state: EditorState,
    needsDate: Boolean,
    onDraft: (ReviewDraft) -> Unit,
    onSave: (halfStars: Int?, body: String, readWhen: ReadWhen?) -> Unit,
    onDelete: () -> Unit,
    onCancel: () -> Unit,
    modifier: Modifier = Modifier,
    today: LocalDate = LocalDate.now(),
) {
    val draft =
        state.draft ?: ReviewDraft(
            state.rating,
            state.body,
            // A written review can stay without a read; a new one (stars alone included) asks when.
            if (state.body.isNotBlank()) WhenRead.Keep else WhenRead.Month,
            today.monthValue,
            today.year,
        )
    val changed = state.draft != null && (draft.body != state.body || draft.halfStars != state.rating)
    var asking by rememberSaveable { mutableStateOf(false) }
    Column(modifier.fillMaxWidth().testTag(JournalTags.EDITOR), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        StarRating(draft.halfStars, { onDraft(draft.copy(halfStars = it)) })
        OutlinedTextField(
            value = draft.body,
            onValueChange = { onDraft(draft.copy(body = it)) },
            label = { Text(stringResource(R.string.journal_review_label)) },
            minLines = 3,
            modifier = Modifier.fillMaxWidth().testTag(JournalTags.EDITOR_BODY),
        )
        if (needsDate) {
            Text(stringResource(R.string.journal_when), style = MaterialTheme.typography.titleSmall)
            Choice(draft.whenRead == WhenRead.Month, stringResource(R.string.journal_when_month), JournalTags.WHEN_MONTH) {
                onDraft(draft.copy(whenRead = WhenRead.Month))
            }
            if (draft.whenRead == WhenRead.Month) {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    val locale = LocalConfiguration.current.locales[0]
                    val months = (1..12).map { it to Month.of(it).getDisplayName(TextStyle.FULL_STANDALONE, locale) }
                    Dropdown(stringResource(R.string.journal_month), months[draft.month - 1].second, months) {
                        onDraft(draft.copy(month = it))
                    }
                    Dropdown(
                        stringResource(R.string.journal_year),
                        draft.year.toString(),
                        (today.year downTo today.year - 80).map { it to it.toString() },
                    ) { onDraft(draft.copy(year = it)) }
                }
            }
            Choice(draft.whenRead == WhenRead.Unknown, stringResource(R.string.journal_when_unknown), JournalTags.WHEN_UNKNOWN) {
                onDraft(draft.copy(whenRead = WhenRead.Unknown))
            }
            if (state.hasReview) {
                Choice(draft.whenRead == WhenRead.Keep, stringResource(R.string.journal_when_keep), "journal-when-keep") {
                    onDraft(draft.copy(whenRead = WhenRead.Keep))
                }
            }
        }
        if (state.saveFailed) {
            Text(stringResource(R.string.draft_save_failed), color = MaterialTheme.colorScheme.error)
        }
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedButton(
                onClick = {
                    val readWhen =
                        when {
                            !needsDate || draft.whenRead == WhenRead.Keep -> null

                            draft.whenRead == WhenRead.Unknown -> ReadWhen(null, null)

                            // A month that has not come yet is this one.
                            else -> ReadWhen(
                                draft.year,
                                if (draft.year ==
                                    today.year
                                ) {
                                    minOf(draft.month, today.monthValue)
                                } else {
                                    draft.month
                                },
                            )
                        }
                    onSave(draft.halfStars, draft.body, readWhen)
                },
                enabled = draft.halfStars != null || draft.body.isNotBlank(),
                modifier = Modifier.testTag(JournalTags.SAVE),
            ) { Text(stringResource(R.string.player_save)) }
            TextButton(onClick = { if (changed) asking = true else onCancel() }) { Text(stringResource(R.string.cancel)) }
            if (state.hasReview) TextButton(onClick = onDelete) { Text(stringResource(R.string.journal_delete_review)) }
        }
    }
    if (asking) {
        DiscardDialog(
            onDiscard = {
                asking = false
                onCancel()
            },
            onKeep = { asking = false },
        )
    }
}

/** Typed text is only thrown away after asking. */
@Composable
internal fun DiscardDialog(
    onDiscard: () -> Unit,
    onKeep: () -> Unit,
) {
    AlertDialog(
        onDismissRequest = onKeep,
        title = { Text(stringResource(R.string.draft_discard_title)) },
        confirmButton = {
            TextButton(onClick = onDiscard, modifier = Modifier.testTag("draft-discard")) { Text(stringResource(R.string.draft_discard)) }
        },
        dismissButton = {
            TextButton(onClick = onKeep, modifier = Modifier.testTag("draft-keep")) { Text(stringResource(R.string.draft_keep)) }
        },
    )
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

/** The editor of a book that has no entry on screen: never read, or left out by a filter. */
@Composable
internal fun PinnedEditor(
    book: JournalBook?,
    editor: EditorState,
    needsDate: Boolean,
    actions: JournalActions,
    workId: Long,
    modifier: Modifier = Modifier,
) {
    Card(modifier.fillMaxWidth()) {
        Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            if (book != null) Text(book.title, style = MaterialTheme.typography.titleMedium)
            ReviewEditor(
                state = editor,
                needsDate = needsDate,
                onDraft = actions.onDraft,
                onSave = { stars, body, readWhen -> actions.onSave(workId, stars, body, readWhen) },
                onDelete = { actions.onDeleteReview(workId) },
                onCancel = actions.onCancelEdit,
            )
        }
    }
}
