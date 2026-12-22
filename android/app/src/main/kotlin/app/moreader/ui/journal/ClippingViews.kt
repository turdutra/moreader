package app.moreader.ui.journal

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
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
import androidx.compose.ui.platform.LocalDensity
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
import app.moreader.ui.clippings.ClippingPicture
import app.moreader.ui.common.formatClock

/**
 * The picture of a page or region clipping, about [widthPx] wide; [download] only when the user asked for a book that
 * is not on the phone.
 */
typealias ClippingImageLoader = suspend (clipping: Clipping, widthPx: Int, download: Boolean) -> ClippingPicture

private const val UNBOUNDED_WIDTH_PX = 600

/** A region or page, cut client-side from the page image. */
@Composable
internal fun ClippingImage(
    clipping: Clipping,
    load: ClippingImageLoader,
    modifier: Modifier = Modifier,
) {
    // An image inside an ebook has no page to draw from: only the reader can show it.
    val inBook = clipping.itemKind != ItemKind.Comic && clipping.itemKind != ItemKind.Pdf
    var download by rememberSaveable(clipping.id) { mutableStateOf(false) }
    BoxWithConstraints(modifier) {
        val width = if (constraints.hasBoundedWidth) constraints.maxWidth else UNBOUNDED_WIDTH_PX
        val picture by
            produceState<ClippingPicture?>(null, clipping.id, clipping.rect, clipping.pageIndex, clipping.itemId, width, download) {
                if (value !is ClippingPicture.Ready) value = null
                value = if (inBook) ClippingPicture.Unavailable else load(clipping, width, download)
            }
        when (val shown = picture) {
            is ClippingPicture.Ready -> {
                Image(
                    shown.bitmap.asImageBitmap(),
                    contentDescription = clipping.note,
                    contentScale = ContentScale.Fit,
                    modifier = Modifier.aspectRatio(shown.bitmap.width.toFloat() / shown.bitmap.height),
                )
            }

            else -> {
                Column(
                    Modifier
                        .fillMaxWidth()
                        .heightIn(min = 96.dp)
                        .background(MaterialTheme.colorScheme.surfaceContainerHighest, RoundedCornerShape(8.dp))
                        .padding(8.dp),
                    verticalArrangement = Arrangement.Center,
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    Text(
                        stringResource(
                            when {
                                inBook -> R.string.clipping_image_in_book
                                shown == ClippingPicture.NotHere -> R.string.clipping_image_not_here
                                shown == ClippingPicture.Unavailable -> R.string.clipping_image_missing
                                else -> R.string.player_loading
                            },
                        ),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    if (shown == ClippingPicture.NotHere) {
                        TextButton(onClick = { download = true }, modifier = Modifier.testTag(JournalTags.loadPicture(clipping.id))) {
                            Text(stringResource(R.string.clipping_image_load))
                        }
                    }
                }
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

/** A small picture of a clipping for a row: the page or region, the first words, or the time. Never downloads. */
@Composable
internal fun ClippingPreview(
    clipping: Clipping,
    load: ClippingImageLoader,
) {
    Box(
        Modifier
            .size(width = 56.dp, height = 56.dp)
            .clip(RoundedCornerShape(8.dp))
            .background(MaterialTheme.colorScheme.surfaceContainerHighest),
        contentAlignment = Alignment.Center,
    ) {
        val small =
            when (clipping.kind) {
                ClippingKind.Quote -> "“${clipping.quote.orEmpty()}”"
                ClippingKind.Moment -> formatClock(clipping.positionS ?: 0.0)
                else -> null
            }
        if (small != null) {
            Text(
                small,
                Modifier.padding(4.dp),
                style = MaterialTheme.typography.labelSmall,
                maxLines = 3,
                overflow = TextOverflow.Ellipsis,
            )
        } else {
            val width = with(LocalDensity.current) { 56.dp.roundToPx() }
            val picture by
                produceState<ClippingPicture?>(null, clipping.id, clipping.rect, clipping.pageIndex, clipping.itemId) {
                    val inBook = clipping.itemKind != ItemKind.Comic && clipping.itemKind != ItemKind.Pdf
                    value = if (inBook) ClippingPicture.Unavailable else load(clipping, width, false)
                }
            val ready = picture as? ClippingPicture.Ready
            if (ready != null) {
                Image(ready.bitmap.asImageBitmap(), contentDescription = clipping.note, contentScale = ContentScale.Crop)
            } else {
                Icon(JournalIcons.Journal, contentDescription = null, tint = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
    }
}

/** A clipping of a book's page: what was kept, its note, and a menu. A tap opens the book at the spot. */
@Composable
internal fun ClippingCard(
    clipping: Clipping,
    load: ClippingImageLoader,
    actions: JournalActions,
    highlighted: Boolean,
    modifier: Modifier = Modifier,
) {
    var menu by remember { mutableStateOf(false) }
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
                if (clipping.itemId != null) {
                    TextButton(
                        onClick = { actions.onOpenClipping(clipping) },
                        modifier = Modifier.testTag(JournalTags.openInBook(clipping.id)),
                    ) { Text(stringResource(R.string.clipping_open)) }
                }
                Spacer(Modifier.weight(1f))
                Box {
                    IconButton(onClick = { menu = true }, modifier = Modifier.testTag(JournalTags.clippingMenu(clipping.id))) {
                        Icon(Icons.Filled.MoreVert, contentDescription = stringResource(R.string.clipping_menu))
                    }
                    DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                        DropdownMenuItem(text = { Text(stringResource(R.string.clipping_edit_note)) }, onClick = {
                            menu = false
                            actions.onEditNote(clipping.id)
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
