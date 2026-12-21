package app.moreader.ui.journal

import android.graphics.Bitmap
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Card
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.data.journal.Clipping
import app.moreader.data.model.ClippingKind
import app.moreader.data.model.ItemKind
import app.moreader.ui.common.formatClock

/** Draws the image of a page or region clipping (the region already cut out); null when it cannot be had now. */
typealias ClippingImageLoader = suspend (Clipping) -> Bitmap?

private sealed interface ImageState {
    data object Loading : ImageState

    data class Ready(
        val bitmap: Bitmap,
    ) : ImageState

    data object Missing : ImageState
}

/** A region or page, cut client-side from the page image. */
@Composable
internal fun ClippingImage(
    clipping: Clipping,
    load: ClippingImageLoader,
    modifier: Modifier = Modifier,
) {
    // An image inside an ebook has no page to draw from: only the reader can show it.
    val inBook = clipping.itemKind != ItemKind.Comic && clipping.itemKind != ItemKind.Pdf
    val state by produceState<ImageState>(ImageState.Loading, clipping.id, clipping.rect, clipping.pageIndex, clipping.itemId) {
        value = if (inBook) ImageState.Missing else load(clipping)?.let { ImageState.Ready(it) } ?: ImageState.Missing
    }
    when (val s = state) {
        is ImageState.Ready -> {
            Image(
                s.bitmap.asImageBitmap(),
                contentDescription = clipping.note,
                contentScale = ContentScale.Fit,
                modifier = modifier.aspectRatio(s.bitmap.width.toFloat() / s.bitmap.height),
            )
        }

        else -> {
            Box(
                modifier.height(96.dp).background(MaterialTheme.colorScheme.surfaceContainerHighest, RoundedCornerShape(8.dp)),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    when {
                        inBook -> stringResource(R.string.clipping_image_in_book)
                        s is ImageState.Missing -> stringResource(R.string.clipping_image_missing)
                        else -> stringResource(R.string.player_loading)
                    },
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
    }
}

@Composable
private fun momentLine(clipping: Clipping): String =
    stringResource(R.string.clipping_moment, formatClock(clipping.positionS ?: 0.0), (clipping.spanS ?: 30.0).toInt())

/** The content of a clipping: the words, the image or the time. */
@Composable
internal fun ClippingBody(
    clipping: Clipping,
    load: ClippingImageLoader,
    maxLines: Int = Int.MAX_VALUE,
) {
    when (clipping.kind) {
        ClippingKind.Quote -> {
            Row {
                Box(Modifier.width(3.dp).heightIn(min = 20.dp).background(MaterialTheme.colorScheme.primary))
                Text(
                    "“${clipping.quote.orEmpty()}”",
                    Modifier.padding(start = 10.dp),
                    style = MaterialTheme.typography.bodyLarge,
                    fontFamily = FontFamily.Serif,
                    fontStyle = FontStyle.Italic,
                    maxLines = maxLines,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }

        ClippingKind.Region, ClippingKind.Page -> {
            ClippingImage(clipping, load, Modifier.fillMaxWidth().heightIn(max = 420.dp).clip(RoundedCornerShape(8.dp)))
        }

        ClippingKind.Moment -> {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Icon(Icons.Filled.PlayArrow, contentDescription = null, tint = MaterialTheme.colorScheme.primary)
                Text(momentLine(clipping), style = MaterialTheme.typography.titleSmall)
            }
        }

        ClippingKind.Unknown -> {}
    }
    clipping.note?.let {
        Text(
            it,
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            maxLines = maxLines,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

/** A card of the quotes wall: the clipping, its book, and a menu. A tap opens the book at the spot. */
@Composable
internal fun ClippingCard(
    clipping: Clipping,
    title: String,
    load: ClippingImageLoader,
    actions: JournalActions,
    highlighted: Boolean,
    modifier: Modifier = Modifier,
) {
    var menu by remember { mutableStateOf(false) }
    var editing by rememberSaveable(clipping.id) { mutableStateOf(false) }
    var deleting by rememberSaveable(clipping.id) { mutableStateOf(false) }
    val gone = stringResource(R.string.clipping_gone)
    Card(
        modifier =
            modifier
                .fillMaxWidth()
                .testTag(JournalTags.clipping(clipping.id))
                .highlight(highlighted)
                .clickable(enabled = clipping.itemId != null, onClickLabel = stringResource(R.string.clipping_open)) {
                    actions.onOpenClipping(clipping)
                },
    ) {
        Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            ClippingBody(clipping, load)
            if (clipping.itemId == null) {
                Text(gone, style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.error)
            }
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    title,
                    Modifier.weight(1f),
                    style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Box {
                    IconButton(onClick = { menu = true }, modifier = Modifier.testTag(JournalTags.clippingMenu(clipping.id))) {
                        Icon(Icons.Filled.MoreVert, contentDescription = stringResource(R.string.clipping_menu))
                    }
                    DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                        DropdownMenuItem(text = { Text(stringResource(R.string.clipping_edit_note)) }, onClick = {
                            menu = false
                            editing = true
                        })
                        DropdownMenuItem(text = { Text(stringResource(R.string.clipping_delete)) }, onClick = {
                            menu = false
                            deleting = true
                        })
                    }
                }
            }
        }
    }
    if (editing) {
        var text by rememberSaveable { mutableStateOf(clipping.note.orEmpty()) }
        AlertDialog(
            onDismissRequest = { editing = false },
            title = { Text(stringResource(R.string.clipping_edit_note)) },
            text = {
                OutlinedTextField(text, { text = it }, label = { Text(stringResource(R.string.clipping_note)) }, maxLines = 5)
            },
            confirmButton = {
                TextButton(onClick = {
                    actions.onNote(clipping.id, text)
                    editing = false
                }) { Text(stringResource(R.string.player_save)) }
            },
            dismissButton = { TextButton(onClick = { editing = false }) { Text(stringResource(R.string.cancel)) } },
        )
    }
    if (deleting) {
        AlertDialog(
            onDismissRequest = { deleting = false },
            title = { Text(stringResource(R.string.clipping_delete_confirm)) },
            confirmButton = {
                TextButton(onClick = {
                    actions.onDelete(clipping.id)
                    deleting = false
                }) { Text(stringResource(R.string.clipping_delete)) }
            },
            dismissButton = { TextButton(onClick = { deleting = false }) { Text(stringResource(R.string.cancel)) } },
        )
    }
}
