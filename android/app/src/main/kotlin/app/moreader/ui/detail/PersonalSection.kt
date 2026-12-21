package app.moreader.ui.detail

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Checkbox
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.data.db.DownloadEntity
import app.moreader.data.model.ReadStatus
import app.moreader.data.model.WorkItem
import app.moreader.data.sync.Folder
import app.moreader.data.sync.MyReview
import app.moreader.ui.common.label
import app.moreader.ui.common.ratingStars
import app.moreader.ui.common.ratingText
import app.moreader.ui.downloads.DownloadPrompt

/** What is the signed-in user's own about a work, from Room (so it shows and changes offline). */
data class WorkPersonal(
    val hidden: Boolean = false,
    val review: MyReview? = null,
    /** Where the user is with the book: the latest read's status, or null. */
    val status: ReadStatus? = null,
    /** The downloads of this work's items, by item id. */
    val downloads: Map<Long, DownloadEntity> = emptyMap(),
    /** The user's own (normal) folders, and the ids of the ones that hold this work. */
    val folders: List<Folder> = emptyList(),
    val inFolders: Set<Long> = emptySet(),
    val downloadPrompt: DownloadPrompt? = null,
)

data class WorkPersonalActions(
    val onHide: () -> Unit,
    val onUnhide: () -> Unit,
    val onStatus: (ReadStatus) -> Unit,
    val onRating: (Int?) -> Unit,
    val onSaveReview: (rating: Int?, body: String, isPrivate: Boolean) -> Unit,
    val onDownload: (WorkItem) -> Unit,
    val onRemoveDownload: (itemId: Long) -> Unit,
    val onRetryDownload: (itemId: Long) -> Unit,
    val onToggleFolder: (folderId: Long, add: Boolean) -> Unit,
    val onConfirmDownload: () -> Unit,
    val onDismissDownload: () -> Unit,
)

object PersonalTags {
    const val HIDE = "personal-hide"
    const val UNHIDE = "personal-unhide"
    const val HIDDEN_BADGE = "personal-hidden-badge"
    const val RATING = "personal-rating"
    const val REVIEW = "personal-review"
    const val REVIEW_TEXT = "personal-review-text"
    const val REVIEW_SAVE = "personal-review-save"
    const val FOLDERS = "personal-folders"

    fun status(status: ReadStatus) = "personal-status-${status.wire}"

    fun rating(halfStars: Int) = "personal-rating-$halfStars"

    fun folder(id: Long) = "personal-folder-$id"
}

private val STATUSES = listOf(ReadStatus.Want, ReadStatus.Reading, ReadStatus.Finished, ReadStatus.Abandoned)

/** Status, rating, review, hide and folders of one work. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun PersonalSection(
    personal: WorkPersonal,
    actions: WorkPersonalActions,
) {
    var reviewDialog by remember { mutableStateOf(false) }
    var foldersDialog by remember { mutableStateOf(false) }
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(stringResource(R.string.personal_title), style = MaterialTheme.typography.titleMedium)
        if (personal.hidden) {
            Text(
                stringResource(R.string.personal_hidden_note),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.testTag(PersonalTags.HIDDEN_BADGE),
            )
        }
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            for (s in STATUSES) {
                FilterChip(
                    selected = personal.status == s,
                    onClick = { actions.onStatus(s) },
                    label = { Text(s.label()) },
                    modifier = Modifier.testTag(PersonalTags.status(s)),
                )
            }
        }
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            RatingMenu(personal.review?.ratingHalfStars, actions.onRating)
            OutlinedButton(onClick = { reviewDialog = true }, modifier = Modifier.testTag(PersonalTags.REVIEW)) {
                Text(
                    stringResource(
                        if (personal.review?.body.isNullOrBlank()) R.string.personal_write_review else R.string.personal_edit_review,
                    ),
                )
            }
        }
        personal.review
            ?.body
            ?.takeIf { it.isNotBlank() }
            ?.let { Text(it, style = MaterialTheme.typography.bodyMedium) }
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            if (personal.hidden) {
                OutlinedButton(onClick = actions.onUnhide, modifier = Modifier.testTag(PersonalTags.UNHIDE)) {
                    Text(stringResource(R.string.personal_unhide))
                }
            } else {
                OutlinedButton(onClick = actions.onHide, modifier = Modifier.testTag(PersonalTags.HIDE)) {
                    Text(stringResource(R.string.personal_hide))
                }
            }
            OutlinedButton(onClick = { foldersDialog = true }, modifier = Modifier.testTag(PersonalTags.FOLDERS)) {
                Text(stringResource(R.string.personal_folders, personal.inFolders.size))
            }
        }
    }
    if (reviewDialog) {
        ReviewDialog(personal.review, onDismiss = { reviewDialog = false }) { rating, body, isPrivate ->
            actions.onSaveReview(rating, body, isPrivate)
            reviewDialog = false
        }
    }
    if (foldersDialog) {
        AlertDialog(
            onDismissRequest = { foldersDialog = false },
            title = { Text(stringResource(R.string.personal_folders_title)) },
            text = {
                if (personal.folders.isEmpty()) {
                    Text(stringResource(R.string.personal_no_folders))
                } else {
                    LazyColumn {
                        items(personal.folders, key = { it.id }) { f ->
                            val inside = f.id in personal.inFolders
                            Row(
                                Modifier
                                    .fillMaxWidth()
                                    .testTag(
                                        PersonalTags.folder(f.id),
                                    ).clickable { actions.onToggleFolder(f.id, !inside) },
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Checkbox(checked = inside, onCheckedChange = { actions.onToggleFolder(f.id, it) })
                                Text(f.name)
                            }
                        }
                    }
                }
            },
            confirmButton = { TextButton(onClick = { foldersDialog = false }) { Text(stringResource(R.string.ok)) } },
        )
    }
}

@Composable
private fun RatingMenu(
    current: Int?,
    onPick: (Int?) -> Unit,
) {
    var open by remember { mutableStateOf(false) }
    Box {
        OutlinedButton(onClick = { open = true }, modifier = Modifier.testTag(PersonalTags.RATING)) {
            Text(
                if (current == null) {
                    stringResource(R.string.personal_rate)
                } else {
                    ratingStars(current) + " " + ratingText(current)
                },
            )
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            DropdownMenuItem(
                text = { Text(stringResource(R.string.personal_no_rating)) },
                onClick = {
                    open = false
                    onPick(null)
                },
            )
            for (half in 1..10) {
                DropdownMenuItem(
                    text = { Text(ratingStars(half) + " " + ratingText(half)) },
                    modifier = Modifier.testTag(PersonalTags.rating(half)),
                    onClick = {
                        open = false
                        onPick(half)
                    },
                )
            }
        }
    }
}

@Composable
private fun ReviewDialog(
    review: MyReview?,
    onDismiss: () -> Unit,
    onSave: (Int?, String, Boolean) -> Unit,
) {
    var body by remember { mutableStateOf(review?.body.orEmpty()) }
    var isPrivate by remember { mutableStateOf(review?.isPrivate ?: true) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.personal_review_title)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(
                    value = body,
                    onValueChange = { body = it.take(MAX_REVIEW) },
                    minLines = 4,
                    modifier = Modifier.fillMaxWidth().testTag(PersonalTags.REVIEW_TEXT),
                )
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(stringResource(R.string.personal_review_private), Modifier.weight(1f))
                    Switch(checked = isPrivate, onCheckedChange = { isPrivate = it })
                }
            }
        },
        confirmButton = {
            TextButton(
                onClick = { onSave(review?.ratingHalfStars, body, isPrivate) },
                modifier = Modifier.testTag(PersonalTags.REVIEW_SAVE),
            ) {
                Text(stringResource(R.string.ok))
            }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.cancel)) } },
    )
}

private const val MAX_REVIEW = 20_000
