package app.moreader.ui.player

import android.text.format.DateUtils
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.ArrowDropDown
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledIconButton
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Slider
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.audio.PlayerChoices
import app.moreader.audio.PlayerStatus
import app.moreader.audio.PlayerUiState
import app.moreader.audio.SleepSpec
import app.moreader.audio.SleepTimer
import app.moreader.ui.common.CoverAspect
import app.moreader.ui.common.CoverImage
import app.moreader.ui.common.MessageState
import app.moreader.ui.common.formatClock
import app.moreader.ui.common.message

/** What the player screen can do, so the screen itself holds no player. */
data class PlayerActions(
    val onClose: () -> Unit,
    val onToggle: () -> Unit,
    val onSeek: (Double) -> Unit,
    val onSkipBack: () -> Unit,
    val onSkipForward: () -> Unit,
    val onPreviousChapter: () -> Unit,
    val onNextChapter: () -> Unit,
    val onGoToChapter: (Int) -> Unit,
    val onSpeed: (Float) -> Unit,
    val onSleep: (SleepSpec?) -> Unit,
    val onSkipSeconds: (back: Int, forward: Int) -> Unit,
    val onAcceptServerPosition: () -> Unit,
    val onDismissServerPosition: () -> Unit,
    val onRetry: () -> Unit,
    val onReturn: () -> Unit = {},
    val onContinueFromHere: () -> Unit = {},
    val onSkipSilence: (Boolean) -> Unit = {},
    val onLouder: (Boolean) -> Unit = {},
    val onRewindAfterPause: (Boolean) -> Unit = {},
    val onChapterButtons: (Boolean) -> Unit = {},
    val onUndoJump: () -> Unit = {},
    val onAcceptInStep: () -> Unit = {},
    val onDismissInStep: () -> Unit = {},
)

/** Keeping what was just heard as a clipping (ADR 0023). */
data class MomentActions(
    /** The moment is the last [spanS] seconds before now. */
    val onSave: (spanS: Int) -> Unit,
    /** How many clippings the book has. */
    val count: Int = 0,
    val onShowList: () -> Unit = {},
)

private val MOMENT_LENGTHS = listOf(15, 30, 60, 120)

private enum class PlayerDialog { Speed, Sleep, Skip }

/** The full player: cover, scrubber over the whole book, transport buttons, speed, sleep timer and the chapter list. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun PlayerScreen(
    state: PlayerUiState,
    actions: PlayerActions,
    modifier: Modifier = Modifier,
    /** Null where there are none to keep (a test of the transport alone). */
    bookmarks: AudioBookmarks? = null,
    /** Null where moments cannot be kept. */
    moments: MomentActions? = null,
) {
    var dialog by remember { mutableStateOf<PlayerDialog?>(null) }
    // The time is taken when the dialog opens: the book goes on playing while the note is typed.
    var newBookmarkAt by remember { mutableStateOf<Double?>(null) }
    var editing by remember { mutableStateOf<AudioBookmark?>(null) }
    Scaffold(
        modifier = modifier.testTag(PlayerTags.FULL),
        containerColor = MaterialTheme.colorScheme.background,
        topBar = {
            TopAppBar(
                title = { Text(stringResource(R.string.player_now_playing)) },
                navigationIcon = {
                    IconButton(onClick = actions.onClose) {
                        Icon(Icons.Filled.KeyboardArrowDown, contentDescription = stringResource(R.string.player_minimise))
                    }
                },
            )
        },
    ) { padding ->
        Box(Modifier.padding(padding).fillMaxSize()) {
            when (state.status) {
                PlayerStatus.Idle -> {
                    MessageState(stringResource(R.string.player_nothing), null)
                }

                PlayerStatus.Error -> {
                    MessageState(
                        title = stringResource(R.string.player_error),
                        body = state.error?.message(),
                        actionLabel = stringResource(R.string.retry),
                        onAction = actions.onRetry,
                    )
                }

                else -> {
                    PlayerBody(
                        state,
                        actions,
                        onDialog = { dialog = it },
                        bookmarks = bookmarks,
                        moments = moments,
                        onNewBookmark = { newBookmarkAt = state.positionS },
                        onEditBookmark = { editing = it },
                    )
                }
            }
        }
    }
    when (dialog) {
        PlayerDialog.Speed -> SpeedDialog(state, actions) { dialog = null }
        PlayerDialog.Sleep -> SleepDialog(state, actions.onSleep) { dialog = null }
        PlayerDialog.Skip -> SkipDialog(state, actions) { dialog = null }
        null -> Unit
    }
    newBookmarkAt?.let { at ->
        BookmarkDialog(
            positionS = at,
            note = "",
            onSave = {
                bookmarks?.onAdd?.invoke(at, it)
                newBookmarkAt = null
            },
            onDismiss = { newBookmarkAt = null },
        )
    }
    editing?.let { bookmark ->
        BookmarkDialog(
            positionS = bookmark.positionS,
            note = bookmark.note.orEmpty(),
            onSave = {
                bookmarks?.onEdit?.invoke(bookmark.id, it)
                editing = null
            },
            onDismiss = { editing = null },
        )
    }
}

@Composable
private fun PlayerBody(
    state: PlayerUiState,
    actions: PlayerActions,
    onDialog: (PlayerDialog) -> Unit,
    bookmarks: AudioBookmarks?,
    moments: MomentActions?,
    onNewBookmark: () -> Unit,
    onEditBookmark: (AudioBookmark) -> Unit,
) {
    var showMarks by remember { mutableStateOf(false) }
    val marksShown = showMarks && state.marks.isNotEmpty()
    LazyColumn(
        Modifier.fillMaxSize(),
        contentPadding = androidx.compose.foundation.layout
            .PaddingValues(horizontal = 24.dp, vertical = 8.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        item {
            CoverImage(state.coverUrl, state.title, Modifier.heightIn(max = 320.dp).aspectRatio(CoverAspect))
        }
        item {
            Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(
                    state.title,
                    style = MaterialTheme.typography.titleLarge,
                    textAlign = TextAlign.Center,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
                if (state.authors.isNotEmpty()) {
                    Text(state.authors, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
                state.chapterTitle?.let {
                    Text(
                        it,
                        style = MaterialTheme.typography.labelLarge,
                        color = MaterialTheme.colorScheme.primary,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        }
        state.visitReturnS?.let { was ->
            item {
                Column(Modifier.fillMaxWidth().testTag(PlayerTags.RETURN), horizontalAlignment = Alignment.CenterHorizontally) {
                    Text(
                        stringResource(R.string.player_return, formatClock(was)),
                        style = MaterialTheme.typography.bodySmall,
                    )
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        TextButton(onClick = actions.onReturn) { Text(stringResource(R.string.player_return_go)) }
                        TextButton(onClick = actions.onContinueFromHere) { Text(stringResource(R.string.player_return_stay)) }
                    }
                }
            }
        }
        state.serverPositionS?.let { server ->
            item {
                Row(
                    Modifier.fillMaxWidth().testTag(PlayerTags.STALE),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text(
                        stringResource(R.string.player_server_ahead, formatClock(server)),
                        Modifier.weight(1f),
                        style = MaterialTheme.typography.bodySmall,
                    )
                    TextButton(onClick = actions.onAcceptServerPosition) { Text(stringResource(R.string.player_jump)) }
                    TextButton(onClick = actions.onDismissServerPosition) { Text(stringResource(R.string.player_stay)) }
                }
            }
        }
        // One question at a time: another device comes first, and a visit is not interrupted.
        state.inStep?.takeIf { state.serverPositionS == null && state.visitReturnS == null }?.let { offer ->
            item {
                Row(
                    Modifier.fillMaxWidth().testTag(PlayerTags.IN_STEP),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text(
                        if (offer.title.isEmpty()) {
                            stringResource(R.string.in_step_read_plain)
                        } else {
                            stringResource(R.string.in_step_read, offer.title)
                        },
                        Modifier.weight(1f),
                        style = MaterialTheme.typography.bodySmall,
                    )
                    TextButton(onClick = actions.onAcceptInStep) { Text(stringResource(R.string.player_jump)) }
                    TextButton(onClick = actions.onDismissInStep) { Text(stringResource(R.string.player_stay)) }
                }
            }
        }
        state.undoS?.let { was ->
            item {
                TextButton(onClick = actions.onUndoJump, modifier = Modifier.testTag(PlayerTags.UNDO)) {
                    Text(stringResource(R.string.player_undo, formatClock(was)))
                }
            }
        }
        item { Scrubber(state, actions.onSeek) }
        item {
            Row(
                Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceEvenly,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                IconButton(onClick = actions.onPreviousChapter) {
                    Icon(PlayerIcons.PreviousChapter, contentDescription = stringResource(R.string.player_previous_chapter))
                }
                SkipButton(
                    PlayerIcons.SkipBack,
                    state.skipBackS,
                    stringResource(R.string.player_skip_back, state.skipBackS),
                    actions.onSkipBack,
                )
                FilledIconButton(onClick = actions.onToggle, modifier = Modifier.size(64.dp).testTag(PlayerTags.TOGGLE)) {
                    Icon(
                        if (state.playing) PlayerIcons.Pause else Icons.Filled.PlayArrow,
                        contentDescription = stringResource(if (state.playing) R.string.player_pause else R.string.player_play),
                        modifier = Modifier.size(36.dp),
                    )
                }
                SkipButton(
                    PlayerIcons.SkipForward,
                    state.skipForwardS,
                    stringResource(R.string.player_skip_forward, state.skipForwardS),
                    actions.onSkipForward,
                )
                IconButton(onClick = actions.onNextChapter) {
                    Icon(PlayerIcons.NextChapter, contentDescription = stringResource(R.string.player_next_chapter))
                }
            }
        }
        item {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceEvenly, verticalAlignment = Alignment.CenterVertically) {
                OutlinedButton(onClick = { onDialog(PlayerDialog.Speed) }, modifier = Modifier.testTag(PlayerTags.SPEED)) {
                    Text(stringResource(R.string.player_speed_value, speedText(state.speed)))
                }
                OutlinedButton(onClick = { onDialog(PlayerDialog.Sleep) }, modifier = Modifier.testTag(PlayerTags.SLEEP)) {
                    Icon(PlayerIcons.Sleep, contentDescription = null, modifier = Modifier.size(18.dp))
                    Text(sleepLabel(state), modifier = Modifier.padding(start = 6.dp))
                }
                TextButton(onClick = { onDialog(PlayerDialog.Skip) }) { Text(stringResource(R.string.player_skip_settings)) }
            }
        }
        if (moments != null) {
            item { MomentButtons(moments) }
        }
        if (bookmarks != null) {
            item {
                OutlinedButton(onClick = onNewBookmark, modifier = Modifier.testTag(BookmarkTags.ADD)) {
                    Text(stringResource(R.string.player_bookmark_add))
                }
            }
            if (bookmarks.items.isNotEmpty()) {
                item { BookmarksHeading(bookmarks.onExport) }
                items(bookmarks.items, key = { it.id }) { bookmark ->
                    BookmarkRow(
                        bookmark,
                        onOpen = { bookmarks.onOpen(bookmark.positionS) },
                        onEdit = { onEditBookmark(bookmark) },
                        onDelete = { bookmarks.onDelete(bookmark.id) },
                    )
                }
            }
        }
        if (state.chapters.isNotEmpty() || state.marks.isNotEmpty()) {
            item {
                Row(Modifier.fillMaxWidth().padding(top = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                    Icon(PlayerIcons.Chapters, contentDescription = null, modifier = Modifier.size(20.dp))
                    Text(
                        stringResource(if (marksShown) R.string.player_history else R.string.player_chapters),
                        style = MaterialTheme.typography.titleMedium,
                        modifier = Modifier.padding(start = 8.dp).weight(1f),
                    )
                    if (state.marks.isNotEmpty()) {
                        TextButton(onClick = { showMarks = !showMarks }, modifier = Modifier.testTag(PlayerTags.HISTORY)) {
                            Text(stringResource(if (marksShown) R.string.player_chapters else R.string.player_history))
                        }
                    }
                }
            }
        }
        if (marksShown) {
            itemsIndexed(state.marks) { index, mark ->
                val kind = stringResource(if (mark.jump) R.string.player_history_jump else R.string.player_history_pause)
                val whenItWas =
                    DateUtils.getRelativeTimeSpanString(mark.at, System.currentTimeMillis(), DateUtils.MINUTE_IN_MILLIS).toString()
                PlaceRow("$kind · $whenItWas", formatClock(mark.positionS), false, "${PlayerTags.HISTORY}-$index") {
                    actions.onSeek(mark.positionS)
                }
            }
        } else {
            itemsIndexed(state.chapters) { index, chapter ->
                PlaceRow(chapter.title, formatClock(chapter.startS), index == state.chapterIndex, "${PlayerTags.CHAPTERS}-$index") {
                    actions.onGoToChapter(index)
                }
            }
        }
    }
}

/** A place of the book to go to: a chapter, or an entry of "Where I was". */
@Composable
private fun PlaceRow(
    title: String,
    time: String,
    current: Boolean,
    tag: String,
    onClick: () -> Unit,
) {
    Column(Modifier.fillMaxWidth().clickable(onClick = onClick).testTag(tag)) {
        Row(
            Modifier.fillMaxWidth().padding(vertical = 10.dp),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                title,
                Modifier.weight(1f),
                style = MaterialTheme.typography.bodyMedium,
                color = if (current) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurface,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
            Text(time, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        HorizontalDivider()
    }
}

/** "Save moment" (30 seconds) with its length behind the arrow, and the book's clippings. */
@Composable
private fun MomentButtons(moments: MomentActions) {
    var open by remember { mutableStateOf(false) }
    Column(horizontalAlignment = Alignment.CenterHorizontally) {
        Row(horizontalArrangement = Arrangement.spacedBy(1.dp)) {
            Button(onClick = { moments.onSave(DEFAULT_MOMENT_S) }, modifier = Modifier.testTag(PlayerTags.MOMENT)) {
                Text(stringResource(R.string.player_save_moment))
            }
            Box {
                val spoken = stringResource(R.string.player_moment_length)
                Button(
                    onClick = { open = true },
                    modifier = Modifier.width(48.dp).testTag(PlayerTags.MOMENT_LENGTH).semantics { contentDescription = spoken },
                    contentPadding = PaddingValues(horizontal = 4.dp),
                ) { Icon(Icons.Filled.ArrowDropDown, contentDescription = null) }
                DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
                    MOMENT_LENGTHS.forEach { seconds ->
                        DropdownMenuItem(
                            text = { Text(stringResource(R.string.player_moment_seconds, seconds)) },
                            onClick = {
                                open = false
                                moments.onSave(seconds)
                            },
                        )
                    }
                }
            }
        }
        if (moments.count > 0) {
            TextButton(onClick = moments.onShowList) {
                Text(pluralStringResource(R.plurals.moments_in_book, moments.count, moments.count))
            }
        }
    }
}

private const val DEFAULT_MOMENT_S = 30

@Composable
private fun Scrubber(
    state: PlayerUiState,
    onSeek: (Double) -> Unit,
) {
    // While dragging, the thumb follows the finger; the seek happens when it is let go.
    var dragging by remember { mutableStateOf<Float?>(null) }
    val total = state.totalS.coerceAtLeast(1.0).toFloat()
    val shown = dragging ?: state.positionS.toFloat().coerceIn(0f, total)
    val spoken = stringResource(R.string.player_position_of, formatClock(shown.toDouble()), formatClock(state.totalS))
    Column(Modifier.fillMaxWidth()) {
        Slider(
            value = shown,
            onValueChange = { dragging = it },
            onValueChangeFinished = {
                dragging?.let { onSeek(it.toDouble()) }
                dragging = null
            },
            valueRange = 0f..total,
            modifier = Modifier.fillMaxWidth().testTag(PlayerTags.SCRUBBER).semantics { stateDescription = spoken },
        )
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
            Text(formatClock(shown.toDouble()), style = MaterialTheme.typography.labelMedium)
            Text("-" + formatClock((state.totalS - shown).coerceAtLeast(0.0)), style = MaterialTheme.typography.labelMedium)
        }
    }
}

@Composable
private fun SkipButton(
    icon: androidx.compose.ui.graphics.vector.ImageVector,
    seconds: Int,
    description: String,
    onClick: () -> Unit,
) {
    IconButton(onClick = onClick, modifier = Modifier.semantics { contentDescription = description }) {
        Box(contentAlignment = Alignment.Center) {
            Icon(icon, contentDescription = null, modifier = Modifier.size(36.dp))
            Text(seconds.toString(), style = MaterialTheme.typography.labelSmall, modifier = Modifier.padding(top = 4.dp))
        }
    }
}

private fun speedText(speed: Float): String = if (speed % 1f == 0f) speed.toInt().toString() else speed.toString().trimEnd('0')

@Composable
private fun sleepLabel(state: PlayerUiState): String =
    when (state.sleep) {
        null -> {
            stringResource(R.string.player_sleep)
        }

        is SleepTimer.AtPosition -> {
            stringResource(R.string.player_sleep_chapter_short)
        }

        is SleepTimer.At -> {
            val left = ((state.sleepRemainingMs ?: 0) + 999) / 1000
            "%d:%02d".format(left / 60, left % 60)
        }
    }

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun SpeedDialog(
    state: PlayerUiState,
    actions: PlayerActions,
    onDismiss: () -> Unit,
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.player_speed)) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState())) {
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    for (speed in PlayerChoices.SPEEDS) {
                        FilterChip(
                            selected = speed == state.speed,
                            onClick = {
                                actions.onSpeed(speed)
                                onDismiss()
                            },
                            label = { Text(stringResource(R.string.player_speed_value, speedText(speed))) },
                        )
                    }
                }
                SwitchRow(stringResource(R.string.player_skip_silence), state.skipSilence, PlayerTags.SKIP_SILENCE, actions.onSkipSilence)
                SwitchRow(stringResource(R.string.player_louder), state.louder, PlayerTags.LOUDER, actions.onLouder)
            }
        },
        confirmButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.player_close_dialog)) } },
    )
}

@Composable
private fun SwitchRow(
    label: String,
    checked: Boolean,
    tag: String,
    onChange: (Boolean) -> Unit,
) {
    Row(
        Modifier
            .fillMaxWidth()
            .toggleable(checked, role = Role.Switch, onValueChange = onChange)
            .testTag(tag)
            .padding(vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(label, Modifier.weight(1f).padding(end = 12.dp))
        Switch(checked = checked, onCheckedChange = null)
    }
}

@Composable
private fun SleepDialog(
    state: PlayerUiState,
    onSelect: (SleepSpec?) -> Unit,
    onDismiss: () -> Unit,
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.player_sleep_title)) },
        text = {
            Column {
                ChoiceRow(stringResource(R.string.player_sleep_off), selected = state.sleep == null) {
                    onSelect(null)
                    onDismiss()
                }
                for (minutes in SleepSpec.MINUTES) {
                    ChoiceRow(stringResource(R.string.duration_minutes, minutes), selected = false) {
                        onSelect(SleepSpec.Minutes(minutes))
                        onDismiss()
                    }
                }
                ChoiceRow(stringResource(R.string.player_sleep_chapter), selected = state.sleep is SleepTimer.AtPosition) {
                    onSelect(SleepSpec.EndOfChapter)
                    onDismiss()
                }
            }
        },
        confirmButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.cancel)) } },
    )
}

@Composable
private fun SkipDialog(
    state: PlayerUiState,
    actions: PlayerActions,
    onDismiss: () -> Unit,
) {
    var back by remember { mutableIntStateOf(state.skipBackS) }
    var forward by remember { mutableIntStateOf(state.skipForwardS) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.player_skip_settings)) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(stringResource(R.string.player_skip_back_label))
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    for (s in PlayerChoices.SKIP_BACK) FilterChip(selected = back == s, onClick = { back = s }, label = { Text("$s s") })
                }
                Text(stringResource(R.string.player_skip_forward_label))
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    for (s in PlayerChoices.SKIP_FORWARD) {
                        FilterChip(
                            selected = forward == s,
                            onClick = { forward = s },
                            label = { Text("$s s") },
                        )
                    }
                }
                // These two take effect at once.
                SwitchRow(stringResource(R.string.player_rewind), state.rewindAfterPause, PlayerTags.REWIND, actions.onRewindAfterPause)
                SwitchRow(
                    stringResource(R.string.player_chapter_buttons),
                    state.chapterButtons,
                    PlayerTags.CHAPTER_BUTTONS,
                    actions.onChapterButtons,
                )
            }
        },
        confirmButton = {
            Button(onClick = {
                actions.onSkipSeconds(back, forward)
                onDismiss()
            }) { Text(stringResource(R.string.player_save)) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.cancel)) } },
    )
}

@Composable
private fun ChoiceRow(
    label: String,
    selected: Boolean,
    onClick: () -> Unit,
) {
    Row(
        Modifier.fillMaxWidth().selectable(selected = selected, onClick = onClick).padding(vertical = 2.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        RadioButton(selected = selected, onClick = null)
        Text(label, Modifier.padding(start = 12.dp))
    }
}
