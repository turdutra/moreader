package app.moreader.ui.detail

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowForward
import androidx.compose.material.icons.filled.ArrowDropDown
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.data.db.DownloadEntity
import app.moreader.data.download.DownloadState
import app.moreader.data.instep.InStepEntry
import app.moreader.data.model.ReadStatus
import app.moreader.data.model.WorkDetail
import app.moreader.data.model.WorkItem
import app.moreader.ui.FormatIcons
import app.moreader.ui.common.LocalShelved
import app.moreader.ui.common.formatBytes
import app.moreader.ui.common.formatClock
import app.moreader.ui.common.label
import app.moreader.ui.common.ratingText
import app.moreader.ui.downloads.DownloadControl
import app.moreader.ui.downloads.DownloadTags

/** A file of an item, for sizes and the file details. */
data class BookFile(
    val path: String,
    val size: Long,
    val missing: Boolean,
    val durationSeconds: Double? = null,
)

internal enum class BookDialog { PromptReview, EditReview, History, Folders, Notes, Details }

private val STATUSES = listOf(ReadStatus.Want, ReadStatus.Reading, ReadStatus.Finished, ReadStatus.Abandoned)

@Composable
private fun Format.name(): String = item.kind.label() + (number?.let { " $it" } ?: "")

/**
 * The one row of buttons of a book page (Read or Listen, Download, the stars and Status), my review and the downloads
 * under it, and the dialogs they and the gear ([BookGear], in the page's top bar) open.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun BookActions(
    work: WorkDetail,
    formats: List<Format>,
    files: Map<Long, List<BookFile>>,
    personal: WorkPersonal?,
    actions: WorkPersonalActions?,
    onListen: (Long) -> Unit,
    onRead: ((WorkItem) -> Unit)?,
    /** The open dialog, shared with the gear. */
    openDialog: MutableState<BookDialog?>,
    admin: Boolean,
    onOpenFolder: (Long) -> Unit,
    /**
     * Opens the book's entry in the Journal, with the review editor when `edit` (ADR 0023). The personal part of the
     * page is then one line leading there; null keeps the review dialog here (no journal).
     */
    onJournal: ((edit: Boolean) -> Unit)? = null,
    onClippings: () -> Unit = {},
    onLook: ((WorkItem) -> Unit)? = null,
    inStep: InStepEntry? = null,
    onAskInStep: (Long) -> Unit = {},
) {
    var dialog by openDialog
    // The rating just tapped (the stored one arrives a moment later), and whether clearing it was asked.
    var picked by rememberSaveable { mutableStateOf<Int?>(null) }
    var clearing by rememberSaveable { mutableStateOf(false) }
    val mine = personal?.takeIf { actions != null }
    val rating =
        if (mine != null && (mine.review != null || mine.reviewKnown)) {
            mine.review?.ratingHalfStars
        } else {
            work.summary.ratingHalfStars
        }
    val status =
        if (mine != null && (mine.status != null || mine.readsKnown)) mine.status else work.summary.readStatus
    val body = mine?.review?.body.orEmpty()

    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        FlowRow(
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            itemVerticalAlignment = Alignment.CenterVertically,
        ) {
            ReadButton(formats, work, onListen, onRead, onLook, inStep, onAskInStep)
            if (mine != null && actions != null) {
                DownloadMenu(formats, files, mine.downloads, actions.onDownload)
                if (onJournal ==
                    null
                ) {
                    Rating(rating, actions) {
                        picked = it
                        clearing = it == null
                        if (it != null) dialog = BookDialog.PromptReview
                    }
                }
                StatusMenu(status, actions.onStatus) { dialog = BookDialog.History }
            }
        }
        if (mine != null && actions != null && onJournal != null) {
            PersonalLine(rating, body, actions, onJournal) {
                clearing = it == null
                if (it != null) {
                    picked = it
                    dialog = BookDialog.PromptReview
                }
            }
        }
        if (mine != null && mine.clippings > 0 && onJournal != null) {
            TextButton(onClick = onClippings, modifier = Modifier.testTag(PersonalTags.CLIPPINGS)) {
                Text(pluralStringResource(R.plurals.clippings_count, mine.clippings, mine.clippings))
            }
        }
        if (clearing && rating != null) {
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), itemVerticalAlignment = Alignment.CenterVertically) {
                Text(stringResource(R.string.personal_clear_question, ratingText(rating)))
                Button(
                    onClick = {
                        clearing = false
                        actions?.onRating?.invoke(null)
                    },
                    modifier = Modifier.testTag(PersonalTags.CLEAR),
                ) {
                    Text(stringResource(R.string.personal_clear_rating))
                }
                TextButton(onClick = { clearing = false }, modifier = Modifier.testTag(PersonalTags.KEEP)) {
                    Text(stringResource(R.string.personal_keep_rating))
                }
            }
        }
        if (mine != null && actions != null) {
            Downloads(formats, mine.downloads, actions)
            if (body.isNotBlank() && onJournal == null) Review(body) { dialog = BookDialog.EditReview }
            val inside = if (LocalShelved.current) emptyList() else mine.folders.filter { it.id in mine.inFolders }
            if (inside.isNotEmpty()) {
                FlowRow(horizontalArrangement = Arrangement.spacedBy(4.dp), itemVerticalAlignment = Alignment.CenterVertically) {
                    Text(stringResource(R.string.personal_in_folders), style = MaterialTheme.typography.bodySmall)
                    for (folder in inside) {
                        TextButton(onClick = { onOpenFolder(folder.id) }, contentPadding = PaddingValues(4.dp)) { Text(folder.name) }
                    }
                }
            }
        }
    }

    val close = {
        dialog = null
        picked = null
    }
    when (dialog) {
        null -> {
            Unit
        }

        BookDialog.PromptReview, BookDialog.EditReview -> {
            if (onJournal != null) {
                // The writing happens in the Journal: here only the offer (ADR 0023).
                ReviewPrompt(
                    onWrite = {
                        close()
                        onJournal(true)
                    },
                    onSkip = close,
                )
            } else if (actions != null) {
                val stars = picked ?: rating
                ReviewDialog(
                    body = body,
                    prompt = dialog == BookDialog.PromptReview,
                    onSave = {
                        actions.onSaveReview(stars, it)
                        close()
                    },
                    onDelete = {
                        actions.onSaveReview(stars, "")
                        close()
                    },
                    onDismiss = close,
                )
            }
        }

        BookDialog.History -> {
            if (mine != null && actions != null) {
                HistoryDialog(mine.reads, actions.onSaveRead, actions.onDeleteRead, close)
            }
        }

        BookDialog.Folders -> {
            if (mine != null && actions != null) FoldersDialog(mine, actions.onToggleFolder, close)
        }

        BookDialog.Notes -> {
            if (mine != null && actions != null) {
                NotesDialog(work.items, mine.marks, actions.onDeleteMark, actions.onExportNotes, close)
            }
        }

        BookDialog.Details -> {
            FileDetailsDialog(work, files, admin = admin, onDismiss = close)
        }
    }
}

/** The gear of a book page: what else can be done with the book. Its dialogs are [BookActions]'s. */
@Composable
internal fun BookGear(
    personal: WorkPersonal?,
    actions: WorkPersonalActions?,
    openDialog: MutableState<BookDialog?>,
    /** Set for admins only: the admin tools are in the web client. */
    onOpenInBrowser: (() -> Unit)?,
    /** Opens "Identify"; null for who may not. */
    onIdentify: (() -> Unit)?,
    /** Opens "Delete…"; null when nothing of the book can be deleted. */
    onDelete: (() -> Unit)?,
    /** The server cannot be reached: "Identify" and "Delete…" are off, and opening the menu tries again. */
    offline: Boolean,
    onRetry: () -> Unit,
    onJournal: ((edit: Boolean) -> Unit)?,
    /** Opens "Follow the voice…"; null for who may not, and where nothing can be done. */
    onFollowVoice: (() -> Unit)? = null,
) {
    var dialog by openDialog
    val mine = personal?.takeIf { actions != null }
    val body = mine?.review?.body.orEmpty()
    GearMenu(
        gearSections(
            onOpenInBrowser != null,
            mine != null,
            mine?.hidden == true,
            body.isNotBlank(),
            onIdentify != null,
            onDelete != null,
            shelved = LocalShelved.current,
            followVoice = onFollowVoice != null,
        ),
        offline = offline,
        onOpen = { if (offline && (onIdentify != null || onDelete != null)) onRetry() },
    ) { entry ->
        when (entry) {
            GearEntry.FollowVoice -> {
                onFollowVoice?.invoke()
            }

            GearEntry.Folders -> {
                dialog = BookDialog.Folders
            }

            GearEntry.Hide -> {
                actions?.onHide?.invoke()
            }

            GearEntry.Unhide -> {
                actions?.onUnhide?.invoke()
            }

            GearEntry.WriteReview, GearEntry.EditReview -> {
                if (onJournal != null) onJournal(true) else dialog = BookDialog.EditReview
            }

            GearEntry.Notes -> {
                dialog = BookDialog.Notes
            }

            GearEntry.FileDetails -> {
                dialog = BookDialog.Details
            }

            GearEntry.Identify -> {
                onIdentify?.invoke()
            }

            GearEntry.OpenInBrowser -> {
                onOpenInBrowser?.invoke()
            }

            GearEntry.Delete -> {
                onDelete?.invoke()
            }
        }
    }
}

/**
 * The stars to rate with. A tap on the rating already given asks to clear it instead: [onPick] then gets null, else
 * the new rating.
 */
@Composable
private fun Rating(
    rating: Int?,
    actions: WorkPersonalActions,
    onPick: (Int?) -> Unit,
) {
    StarRating(
        halfStars = rating,
        onPick = { half ->
            if (starPick(rating, half) == StarPick.ConfirmClear) {
                onPick(null)
            } else {
                onPick(half)
                actions.onRating(half)
            }
        },
    )
}

/** My part of the page in one line: the stars, how my review starts, and the way to it in the Journal. */
@Composable
private fun PersonalLine(
    rating: Int?,
    body: String,
    actions: WorkPersonalActions,
    onJournal: (edit: Boolean) -> Unit,
    onPick: (Int?) -> Unit,
) {
    Row(
        Modifier.fillMaxWidth().testTag(PersonalTags.JOURNAL),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Rating(rating, actions, onPick)
        val write = body.isBlank()
        Text(
            if (write) stringResource(R.string.journal_write_review) else body,
            Modifier
                .weight(1f)
                .clickable { onJournal(write) }
                .padding(vertical = 8.dp)
                .testTag(PersonalTags.REVIEW_BODY),
            style = MaterialTheme.typography.bodyMedium,
            color = if (write) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurface,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        IconButton(onClick = { onJournal(false) }, modifier = Modifier.testTag(PersonalTags.OPEN_JOURNAL)) {
            Icon(Icons.AutoMirrored.Filled.ArrowForward, contentDescription = stringResource(R.string.book_review_open))
        }
    }
}

@Composable
internal fun PrimaryLabel.text(): String =
    when (this) {
        PrimaryLabel.Read -> stringResource(R.string.read_start)
        PrimaryLabel.Listen -> stringResource(R.string.action_listen)
        is PrimaryLabel.ContinuePercent -> stringResource(R.string.read_continue, percent)
        is PrimaryLabel.ContinueAt -> stringResource(R.string.action_listen_continue, formatClock(seconds))
    }

/** The same beside another button: each says what it does. */
@Composable
private fun PrimaryLabel.textOfTwo(audio: Boolean): String =
    when (this) {
        is PrimaryLabel.ContinuePercent -> {
            val percent = stringResource(R.string.continue_item_percent, percent)
            stringResource(if (audio) R.string.action_listen_at else R.string.read_at, percent)
        }

        is PrimaryLabel.ContinueAt -> {
            stringResource(R.string.action_listen_at, formatClock(seconds))
        }

        else -> {
            text()
        }
    }

/** Read and Listen, each at its own place, and behind the ▾ of the first all the formats with how far they are. */
@Composable
private fun ReadButton(
    formats: List<Format>,
    work: WorkDetail,
    onListen: (Long) -> Unit,
    onRead: ((WorkItem) -> Unit)?,
    onLook: ((WorkItem) -> Unit)?,
    inStep: InStepEntry?,
    onAskInStep: (Long) -> Unit,
) {
    fun open(format: Format) {
        if (format.audio) onListen(format.item.id) else onRead?.invoke(format.item)
    }
    // Without a reader only the audiobooks can be opened.
    val usable = if (onRead == null) formats.filter { it.audio } else formats
    val buttons = mainFormats(formats, canRead = onRead != null)
    val primary = buttons.firstOrNull()
    if (primary == null) {
        if (work.hasDetail && (work.items.isEmpty() || work.items.all { it.missing })) {
            Button(onClick = {}, enabled = false, modifier = Modifier.testTag(DetailTags.PRIMARY_MISSING)) {
                Text(stringResource(R.string.work_missing))
            }
        }
        return
    }
    var menu by remember { mutableStateOf(false) }
    // Books and comics can be looked at without moving the place; an audiobook cannot.
    val lookable = if (onLook == null) emptyList() else usable.filter { !it.audio && !it.item.missing }
    val choose = usable.size > 1 || lookable.isNotEmpty()
    // The one used last stands out.
    val last = formatToOpen(formats, canRead = onRead != null)

    @Composable
    fun colors(format: Format) = if (format == last) ButtonDefaults.buttonColors() else ButtonDefaults.filledTonalButtonColors()
    Row(horizontalArrangement = Arrangement.spacedBy(1.dp)) {
        Button(
            onClick = { open(primary) },
            shape = if (choose) RoundedCornerShape(20.dp, 4.dp, 4.dp, 20.dp) else RoundedCornerShape(20.dp),
            colors = colors(primary),
            modifier = Modifier.testTag(if (primary.audio) DetailTags.listen(primary.item.id) else DetailTags.read(primary.item.id)),
        ) {
            val label = primaryLabel(primary)
            Text(if (buttons.size > 1) label.textOfTwo(primary.audio) else label.text())
        }
        if (choose) {
            Box {
                val spoken = stringResource(if (usable.size > 1) R.string.detail_choose_format else R.string.detail_read_options)
                Button(
                    onClick = { menu = true },
                    shape = RoundedCornerShape(4.dp, 20.dp, 20.dp, 4.dp),
                    colors = colors(primary),
                    contentPadding = PaddingValues(horizontal = 4.dp),
                    modifier = Modifier.width(40.dp).testTag(DetailTags.CHOOSE).semantics { contentDescription = spoken },
                ) {
                    Icon(Icons.Filled.ArrowDropDown, contentDescription = null)
                }
                DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                    for (format in usable) {
                        DropdownMenuItem(
                            text = { TwoLines(format.name(), progressText(formatProgress(format))) },
                            enabled = !format.item.missing,
                            onClick = {
                                menu = false
                                open(format)
                            },
                            modifier = Modifier.testTag(DetailTags.format(format.item.id)),
                        )
                    }
                    val target = usable.firstOrNull { it.item.id == inStep?.itemId }
                    if (inStep != null && target != null) {
                        DropdownMenuItem(
                            text = {
                                Text(
                                    stringResource(
                                        if (inStep.read) {
                                            R.string.in_step_read_from_listening
                                        } else {
                                            R.string.in_step_listen_from_reading
                                        },
                                    ),
                                )
                            },
                            onClick = {
                                menu = false
                                onAskInStep(inStep.itemId)
                                open(target)
                            },
                            modifier = Modifier.testTag(DetailTags.IN_STEP),
                        )
                    }
                    for (format in lookable) {
                        DropdownMenuItem(
                            text = {
                                Text(
                                    if (lookable.size > 1) {
                                        stringResource(R.string.detail_just_look_format, format.name())
                                    } else {
                                        stringResource(R.string.detail_just_look)
                                    },
                                )
                            },
                            onClick = {
                                menu = false
                                onLook?.invoke(format.item)
                            },
                            modifier = Modifier.testTag(DetailTags.look(format.item.id)),
                        )
                    }
                }
            }
        }
    }
    buttons.getOrNull(1)?.let { audiobook ->
        Button(
            onClick = { open(audiobook) },
            colors = colors(audiobook),
            contentPadding = ButtonDefaults.ButtonWithIconContentPadding,
            modifier = Modifier.testTag(DetailTags.listen(audiobook.item.id)),
        ) {
            Icon(FormatIcons.Headphones, contentDescription = null, modifier = Modifier.size(ButtonDefaults.IconSize))
            Spacer(Modifier.width(ButtonDefaults.IconSpacing))
            Text(primaryLabel(audiobook).textOfTwo(audio = true))
        }
    }
}

@Composable
private fun progressText(progress: FormatProgress): String =
    when (progress) {
        FormatProgress.Missing -> stringResource(R.string.work_missing)
        FormatProgress.NotStarted -> stringResource(R.string.progress_not_started)
        FormatProgress.Finished -> stringResource(R.string.progress_finished)
        is FormatProgress.Percent -> stringResource(R.string.continue_item_percent, progress.percent)
        is FormatProgress.Time -> formatClock(progress.seconds) + " · " + stringResource(R.string.continue_item_percent, progress.percent)
    }

@Composable
private fun TwoLines(
    title: String,
    detail: String?,
) {
    Column(Modifier.padding(vertical = 4.dp)) {
        Text(title)
        if (detail != null) {
            Text(detail, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}

/**
 * Download for offline use, shaped like the Read button: the main part downloads the format Read would open (the
 * one being read, else the first), the arrow lists every format with its size.
 */
@Composable
private fun DownloadMenu(
    formats: List<Format>,
    files: Map<Long, List<BookFile>>,
    downloads: Map<Long, DownloadEntity>,
    onDownload: (WorkItem) -> Unit,
) {
    var open by remember { mutableStateOf(false) }
    val offered = formats.filterNot { it.item.missing && downloads[it.item.id] == null }
    val primary = primaryFormat(offered) ?: offered.firstOrNull() ?: return

    fun sizeOf(format: Format) = files[format.item.id]?.filterNot { it.missing }?.sumOf { it.size }?.takeIf { it > 0 }
    val row = downloads[primary.item.id]
    val choose = offered.size > 1
    Row(horizontalArrangement = Arrangement.spacedBy(1.dp)) {
        OutlinedButton(
            onClick = { onDownload(primary.item) },
            // What is there or on its way is managed by its line under the buttons.
            enabled = row == null && !primary.item.missing,
            shape = if (choose) RoundedCornerShape(20.dp, 4.dp, 4.dp, 20.dp) else RoundedCornerShape(20.dp),
            modifier = Modifier.testTag(DetailTags.DOWNLOAD),
        ) {
            Text(
                when (row?.state) {
                    null -> sizeOf(primary)?.let { stringResource(R.string.download_action_size, formatBytes(it)) }
                        ?: stringResource(R.string.download_action)

                    DownloadState.COMPLETE -> stringResource(R.string.download_action_done)

                    DownloadState.FAILED -> stringResource(R.string.download_menu_failed)

                    else -> stringResource(R.string.download_menu_running)
                },
            )
        }
        if (choose) {
            Box {
                val spoken = stringResource(R.string.download_choose_format)
                OutlinedButton(
                    onClick = { open = true },
                    shape = RoundedCornerShape(4.dp, 20.dp, 20.dp, 4.dp),
                    contentPadding = PaddingValues(horizontal = 4.dp),
                    modifier = Modifier.width(40.dp).testTag(DetailTags.DOWNLOAD_CHOOSE).semantics { contentDescription = spoken },
                ) {
                    Icon(Icons.Filled.ArrowDropDown, contentDescription = null)
                }
                DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
                    for (format in offered) {
                        val state = downloads[format.item.id]
                        val detail =
                            when (state?.state) {
                                null -> sizeOf(format)?.let { formatBytes(it) }
                                DownloadState.COMPLETE -> stringResource(R.string.download_done, formatBytes(state.bytes))
                                DownloadState.FAILED -> stringResource(R.string.download_menu_failed)
                                else -> stringResource(R.string.download_menu_running)
                            }
                        DropdownMenuItem(
                            text = { TwoLines(format.name(), detail) },
                            enabled = state == null,
                            onClick = {
                                open = false
                                onDownload(format.item)
                            },
                            modifier = Modifier.testTag(DownloadTags.button(format.item.id)),
                        )
                    }
                }
            }
        }
    }
}

/** The downloads of this book: progress, cancel, retry, remove. */
@Composable
private fun Downloads(
    formats: List<Format>,
    downloads: Map<Long, DownloadEntity>,
    actions: WorkPersonalActions,
) {
    for (format in formats) {
        val row = downloads[format.item.id] ?: continue
        Column {
            if (formats.size > 1) Text(format.name(), style = MaterialTheme.typography.labelMedium)
            DownloadControl(
                row = row,
                onDownload = { actions.onDownload(format.item) },
                onRemove = { actions.onRemoveDownload(format.item.id) },
                onRetry = { actions.onRetryDownload(format.item.id) },
                itemId = format.item.id,
            )
        }
    }
}

@Composable
private fun StatusMenu(
    status: ReadStatus?,
    onStatus: (ReadStatus) -> Unit,
    onHistory: () -> Unit,
) {
    var open by remember { mutableStateOf(false) }
    Box {
        OutlinedButton(onClick = { open = true }, modifier = Modifier.testTag(PersonalTags.STATUS)) {
            Text(status?.takeIf { it != ReadStatus.Unknown }?.label() ?: stringResource(R.string.detail_status))
            Icon(Icons.Filled.ArrowDropDown, contentDescription = null)
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            for (s in STATUSES) {
                DropdownMenuItem(
                    text = { Text(s.label()) },
                    trailingIcon =
                        if (status == s) {
                            { Icon(Icons.Filled.Check, contentDescription = stringResource(R.string.detail_status_selected)) }
                        } else {
                            null
                        },
                    onClick = {
                        open = false
                        onStatus(s)
                    },
                    modifier = Modifier.testTag(PersonalTags.status(s)),
                )
            }
            HorizontalDivider()
            DropdownMenuItem(
                text = { Text(stringResource(R.string.history_menu)) },
                onClick = {
                    open = false
                    onHistory()
                },
                modifier = Modifier.testTag(PersonalTags.HISTORY),
            )
        }
    }
}

private fun GearEntry.tag() =
    when (this) {
        GearEntry.Folders -> PersonalTags.FOLDERS
        GearEntry.Hide -> PersonalTags.HIDE
        GearEntry.Unhide -> PersonalTags.UNHIDE
        GearEntry.WriteReview, GearEntry.EditReview -> PersonalTags.REVIEW
        GearEntry.Notes -> PersonalTags.NOTES
        GearEntry.FileDetails -> DetailTags.FILE_DETAILS
        GearEntry.FollowVoice -> DetailTags.FOLLOW_VOICE
        GearEntry.Identify -> DetailTags.IDENTIFY
        GearEntry.OpenInBrowser -> DetailTags.OPEN_IN_BROWSER
        GearEntry.Delete -> DetailTags.DELETE
    }

private fun GearEntry.title() =
    when (this) {
        GearEntry.Folders -> R.string.gear_folders
        GearEntry.Hide -> R.string.gear_hide
        GearEntry.Unhide -> R.string.personal_unhide
        GearEntry.WriteReview -> R.string.gear_write_review
        GearEntry.EditReview -> R.string.gear_edit_review
        GearEntry.Notes -> R.string.gear_notes
        GearEntry.FileDetails -> R.string.gear_file_details
        GearEntry.FollowVoice -> R.string.gear_follow_voice
        GearEntry.Identify -> R.string.gear_identify
        GearEntry.OpenInBrowser -> R.string.gear_open_in_browser
        GearEntry.Delete -> R.string.gear_delete
    }

@Composable
private fun GearMenu(
    sections: GearSections,
    offline: Boolean,
    onOpen: () -> Unit,
    onSelect: (GearEntry) -> Unit,
) {
    var open by remember { mutableStateOf(false) }
    Box {
        IconButton(
            onClick = {
                open = true
                onOpen()
            },
            modifier = Modifier.testTag(DetailTags.GEAR),
        ) {
            Icon(Icons.Filled.Settings, contentDescription = stringResource(R.string.gear_menu))
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            val item: @Composable (GearEntry) -> Unit = { entry ->
                val needsServer = offline && (entry == GearEntry.Identify || entry == GearEntry.Delete)
                DropdownMenuItem(
                    text = {
                        TwoLines(
                            stringResource(entry.title()),
                            if (needsServer) stringResource(R.string.gear_identify_offline) else null,
                        )
                    },
                    enabled = !needsServer,
                    onClick = {
                        open = false
                        onSelect(entry)
                    },
                    modifier = Modifier.testTag(entry.tag()),
                )
            }
            sections.mine.forEach { item(it) }
            if (sections.admin.isNotEmpty()) {
                HorizontalDivider()
                Text(
                    stringResource(R.string.gear_admin),
                    style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(horizontal = 12.dp, vertical = 4.dp).testTag(DetailTags.ADMIN_SECTION),
                )
                sections.admin.forEach { item(it) }
            }
        }
    }
}

/** My review under the buttons: folded when long, a tap edits it. */
@Composable
private fun Review(
    body: String,
    onEdit: () -> Unit,
) {
    var expanded by rememberSaveable { mutableStateOf(false) }
    Column {
        TextButton(onClick = onEdit, modifier = Modifier.testTag(PersonalTags.REVIEW_BODY), contentPadding = PaddingValues(0.dp)) {
            Text(
                body,
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurface,
                maxLines = if (expanded || !isLongReview(body)) Int.MAX_VALUE else 3,
            )
        }
        if (isLongReview(body)) {
            TextButton(onClick = { expanded = !expanded }) {
                Text(stringResource(if (expanded) R.string.show_less else R.string.show_all))
            }
        }
    }
}
