package app.moreader.ui.clippings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.SheetValue
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.Saver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.data.api.ApiJson
import app.moreader.data.journal.ClipRefusal
import app.moreader.data.journal.ClipResult
import app.moreader.data.journal.ClippingRepository
import app.moreader.ui.common.formatClock
import app.moreader.ui.journal.DiscardDialog
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.launch
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull
import java.util.UUID

object SaveSheetTags {
    const val ROOT = "save-clip-sheet"
    const val NOTE = "save-clip-note"
    const val SAVE = "save-clip-save"
    const val CANCEL = "save-clip-cancel"
}

/** What is about to be kept, as it was when its button was pressed (ADR 0023). */
@Serializable
sealed interface PendingClip {
    val itemId: Long

    /** The id the clipping gets: Save pressed again after a restart stores it once. */
    val id: String

    @Serializable
    data class Quote(
        override val itemId: Long,
        val locator: JsonObject,
        val highlightId: String? = null,
        override val id: String = newClipId(),
    ) : PendingClip

    /** [page] is 0 for the first. */
    @Serializable
    data class Page(
        override val itemId: Long,
        val page: Int,
        override val id: String = newClipId(),
    ) : PendingClip

    @Serializable
    data class Moment(
        override val itemId: Long,
        val startS: Double,
        val spanS: Double,
        override val id: String = newClipId(),
    ) : PendingClip
}

private fun newClipId() = UUID.randomUUID().toString()

suspend fun ClippingRepository.save(
    clip: PendingClip,
    note: String,
): ClipResult =
    when (clip) {
        is PendingClip.Quote -> saveQuote(clip.itemId, clip.locator, clip.highlightId, note, clip.id)
        is PendingClip.Page -> savePage(clip.itemId, clip.page, note, clip.id)
        is PendingClip.Moment -> saveMoment(clip.itemId, clip.startS, clip.spanS, note, clip.id)
    }

/** The words for a refused save. */
@Composable
fun refusalText(reason: ClipRefusal): String =
    stringResource(
        when (reason) {
            ClipRefusal.TextTooLong -> R.string.clipping_failed_too_long
            ClipRefusal.TooMany -> R.string.clipping_failed_too_many
            ClipRefusal.UnknownBook, ClipRefusal.Failed -> R.string.clipping_failed
        },
    )

private val PendingSaver =
    Saver<PendingClip?, String>(
        save = { clip -> clip?.let { ApiJson.encodeToString(PendingClip.serializer(), it) } },
        restore = { ApiJson.decodeFromString(PendingClip.serializer(), it) },
    )

/**
 * The sheet that asks for a note before a clipping is saved: call what is returned with what to keep. It is restored
 * after a rotation, with what was typed.
 */
@Composable
fun rememberSaveSheet(
    clippings: ClippingRepository,
    /** Where a save runs: it goes on when the screen does not. */
    saveScope: CoroutineScope,
): (PendingClip) -> Unit {
    var pending by rememberSaveable(stateSaver = PendingSaver) { mutableStateOf<PendingClip?>(null) }
    pending?.let { clip ->
        SaveClipSheet(
            clip,
            save = { note -> clippings.start(clip.id, saveScope) { clippings.save(clip, note) } },
            running = { clippings.running(clip.id) },
            onDone = {
                clippings.taken(clip.id)
                pending = null
            },
            onRefused = { clippings.taken(clip.id) },
        )
    }
    return remember { { clip -> pending = clip } }
}

/**
 * What is being saved, an optional note, Save and Cancel. The keyboard stays closed until the field is tapped. A typed
 * note is not lost to Back, a tap outside or a swipe, and is only thrown away after asking by Cancel. While a save runs the sheet
 * cannot be closed; [running] gives the save that was started before the sheet was made again.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SaveClipSheet(
    clip: PendingClip,
    save: (note: String) -> Deferred<ClipResult>,
    onDone: () -> Unit,
    running: () -> Deferred<ClipResult>? = { null },
    onRefused: () -> Unit = {},
) {
    val typed = rememberSaveable { mutableStateOf("") }
    var note by typed
    var asking by rememberSaveable { mutableStateOf(false) }
    var refused by rememberSaveable { mutableStateOf<ClipRefusal?>(null) }
    val job = remember { mutableStateOf(running()) }
    val saving = job.value != null
    val scope = rememberCoroutineScope()
    val mayHide =
        remember { { value: SheetValue -> value != SheetValue.Hidden || (job.value == null && typed.value.isBlank()) } }
    val sheet = rememberModalBottomSheetState(skipPartiallyExpanded = true, confirmValueChange = mayHide)
    val leave = {
        when {
            // Back hides the sheet whatever it holds: bring it back.
            job.value != null -> scope.launch { sheet.show() }.let {}

            note.isBlank() -> onDone()

            else -> asking = true
        }
    }
    LaunchedEffect(job.value) {
        when (val result = job.value?.await()) {
            is ClipResult.Saved -> {
                onDone()
            }

            is ClipResult.Refused -> {
                refused = result.reason
                onRefused()
                job.value = null
            }

            null -> {}
        }
    }
    // A short screen (landscape, large fonts): less of the quote, and the buttons never scroll away.
    val low = LocalConfiguration.current.screenHeightDp < LOW_SCREEN_DP
    ModalBottomSheet(onDismissRequest = leave, sheetState = sheet) {
        Column(
            Modifier
                .fillMaxWidth()
                .padding(horizontal = 16.dp)
                .padding(bottom = 16.dp)
                .testTag(SaveSheetTags.ROOT),
        ) {
            Column(
                Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                What(clip, quoteLines = if (low) 2 else 6)
                OutlinedTextField(
                    value = note,
                    onValueChange = { note = it },
                    label = { Text(stringResource(R.string.add_note_optional)) },
                    maxLines = if (low) 2 else 5,
                    enabled = !saving,
                    modifier = Modifier.fillMaxWidth().testTag(SaveSheetTags.NOTE),
                )
                refused?.let { Text(refusalText(it), color = MaterialTheme.colorScheme.error) }
            }
            Row(Modifier.fillMaxWidth().padding(top = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End)) {
                TextButton(onClick = leave, enabled = !saving, modifier = Modifier.testTag(SaveSheetTags.CANCEL)) {
                    Text(stringResource(R.string.cancel))
                }
                Button(
                    onClick = {
                        refused = null
                        job.value = save(note)
                    },
                    enabled = !saving,
                    modifier = Modifier.testTag(SaveSheetTags.SAVE),
                ) { Text(stringResource(R.string.player_save)) }
            }
        }
    }
    if (asking) {
        DiscardDialog(
            onDiscard = {
                asking = false
                onDone()
            },
            onKeep = {
                asking = false
                scope.launch { sheet.show() }
            },
        )
    }
}

private const val LOW_SCREEN_DP = 480

@Composable
private fun What(
    clip: PendingClip,
    quoteLines: Int,
) {
    when (clip) {
        is PendingClip.Quote -> {
            val words = ((clip.locator["text"] as? JsonObject)?.get("highlight") as? JsonPrimitive)?.contentOrNull
            Text(
                "“${words.orEmpty()}”",
                style = MaterialTheme.typography.bodyLarge,
                fontFamily = FontFamily.Serif,
                fontStyle = FontStyle.Italic,
                maxLines = quoteLines,
                overflow = TextOverflow.Ellipsis,
            )
        }

        is PendingClip.Page -> {
            Text(stringResource(R.string.notes_page, clip.page + 1), style = MaterialTheme.typography.titleMedium)
        }

        is PendingClip.Moment -> {
            Text(
                stringResource(R.string.clipping_moment, formatClock(clip.startS), clip.spanS.coerceAtLeast(1.0).toInt()),
                style = MaterialTheme.typography.titleMedium,
            )
        }
    }
}
