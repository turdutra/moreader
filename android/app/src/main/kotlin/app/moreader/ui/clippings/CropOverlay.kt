package app.moreader.ui.clippings

import android.graphics.Bitmap
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import app.moreader.R
import app.moreader.data.journal.CropHandle
import app.moreader.data.journal.PageRect
import app.moreader.data.journal.drag
import app.moreader.data.journal.fittedBounds
import app.moreader.data.journal.handleAt
import app.moreader.ui.journal.DiscardDialog
import kotlinx.coroutines.launch

object CropTags {
    const val ROOT = "crop-overlay"
    const val FRAME = "crop-frame"
    const val SAVE = "crop-save"
    const val CANCEL = "crop-cancel"
    const val NOTE = "crop-note"
}

private val RectSaver =
    listSaver<PageRect, Double>(save = { listOf(it.x, it.y, it.w, it.h) }, restore = { PageRect(it[0], it[1], it[2], it[3]) })

/**
 * The page on its own, fitted to the screen, with a frame over it: the whole page to start with, its corners (or the
 * frame itself) dragged to the region, and a note. With [onSave] null it only shows [initial] outlined.
 *
 * [onSave] answers whether the clipping was stored; only then does the overlay go. A typed [note] is only thrown away
 * after asking.
 */
@Composable
fun CropOverlay(
    load: suspend () -> Bitmap?,
    onDismiss: () -> Unit,
    onSave: (suspend (PageRect, note: String) -> Boolean)?,
    initial: PageRect = PageRect.WHOLE,
) {
    // Kept across a rotation or the process dying, like the frame.
    var note by rememberSaveable { mutableStateOf("") }
    var asking by rememberSaveable { mutableStateOf(false) }
    var saving by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    val leave = { if (note.isBlank()) onDismiss() else asking = true }
    if (asking) {
        DiscardDialog(
            onDiscard = {
                asking = false
                onDismiss()
            },
            onKeep = { asking = false },
        )
    }
    Dialog(
        onDismissRequest = leave,
        properties = DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false, dismissOnClickOutside = false),
    ) {
        var rect by rememberSaveable(stateSaver = RectSaver) { mutableStateOf(initial) }
        var failed by remember { mutableStateOf(false) }
        val bitmap by produceState<Bitmap?>(null) {
            value = load()
            failed = value == null
        }
        Column(
            Modifier
                .fillMaxSize()
                .background(Color.Black)
                .safeDrawingPadding()
                .testTag(CropTags.ROOT),
        ) {
            if (onSave != null) {
                Column(Modifier.padding(horizontal = 16.dp, vertical = 8.dp)) {
                    Text(stringResource(R.string.crop_title), color = Color.White)
                    Text(stringResource(R.string.crop_hint), color = Color.White.copy(alpha = 0.7f))
                }
            }
            Box(Modifier.weight(1f).fillMaxWidth(), contentAlignment = Alignment.Center) {
                val image = bitmap
                when {
                    image != null -> FramedImage(image, rect, editable = onSave != null) { rect = it }
                    failed -> Text(stringResource(R.string.crop_loading_failed), color = Color.White)
                    else -> CircularProgressIndicator()
                }
            }
            if (onSave != null) {
                OutlinedTextField(
                    value = note,
                    onValueChange = { note = it },
                    label = { Text(stringResource(R.string.crop_note)) },
                    maxLines = 3,
                    colors =
                        OutlinedTextFieldDefaults.colors(
                            focusedTextColor = Color.White,
                            unfocusedTextColor = Color.White,
                            focusedLabelColor = Color.White,
                            unfocusedLabelColor = Color.White.copy(alpha = 0.7f),
                        ),
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp).testTag(CropTags.NOTE),
                )
            }
            Row(Modifier.fillMaxWidth().padding(16.dp), horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End)) {
                TextButton(onClick = leave, modifier = Modifier.testTag(CropTags.CANCEL)) {
                    Text(stringResource(if (onSave != null) R.string.cancel else R.string.ok), color = Color.White)
                }
                if (onSave != null) {
                    Button(
                        onClick = {
                            saving = true
                            scope.launch {
                                if (onSave(rect, note)) onDismiss()
                                saving = false
                            }
                        },
                        enabled = bitmap != null && !saving,
                        modifier = Modifier.testTag(CropTags.SAVE),
                    ) {
                        Text(stringResource(R.string.crop_save))
                    }
                }
            }
        }
    }
}

@Composable
private fun FramedImage(
    image: Bitmap,
    rect: PageRect,
    editable: Boolean,
    onChange: (PageRect) -> Unit,
) {
    val current by rememberUpdatedState(rect)
    val density = LocalDensity.current
    BoxWithConstraints(Modifier.fillMaxSize().padding(12.dp)) {
        val width = constraints.maxWidth.toFloat()
        val height = constraints.maxHeight.toFloat()
        val bounds = fittedBounds(width, height, image.width.toFloat(), image.height.toFloat())
        val reach = with(density) { 32.dp.toPx() }
        Image(image.asImageBitmap(), contentDescription = null, contentScale = ContentScale.Fit, modifier = Modifier.fillMaxSize())
        var handle by remember { mutableStateOf(CropHandle.Move) }
        val gestures =
            if (!editable || bounds.width <= 0) {
                Modifier
            } else {
                Modifier.pointerInput(bounds) {
                    detectDragGestures(
                        onDragStart = { at ->
                            handle =
                                handleAt(
                                    current,
                                    ((at.x - bounds.left) / bounds.width).toDouble(),
                                    ((at.y - bounds.top) / bounds.height).toDouble(),
                                    (reach / bounds.width).toDouble(),
                                    (reach / bounds.height).toDouble(),
                                )
                        },
                        onDrag = { change, amount ->
                            change.consume()
                            onChange(
                                drag(current, handle, (amount.x / bounds.width).toDouble(), (amount.y / bounds.height).toDouble()),
                            )
                        },
                    )
                }
            }
        Canvas(Modifier.fillMaxSize().testTag(CropTags.FRAME).then(gestures)) {
            val left = bounds.left + (rect.x * bounds.width).toFloat()
            val top = bounds.top + (rect.y * bounds.height).toFloat()
            val size = Size((rect.w * bounds.width).toFloat(), (rect.h * bounds.height).toFloat())
            // What is left out is dimmed.
            val dim = Color.Black.copy(alpha = 0.55f)
            drawRect(dim, Offset(bounds.left, bounds.top), Size(bounds.width, top - bounds.top))
            drawRect(dim, Offset(bounds.left, top + size.height), Size(bounds.width, bounds.top + bounds.height - top - size.height))
            drawRect(dim, Offset(bounds.left, top), Size(left - bounds.left, size.height))
            drawRect(dim, Offset(left + size.width, top), Size(bounds.left + bounds.width - left - size.width, size.height))
            drawRect(Color.White, Offset(left, top), size, style = Stroke(width = 2.dp.toPx()))
            if (editable) {
                val dot = 8.dp.toPx()
                for (x in listOf(left, left + size.width)) {
                    for (y in listOf(top, top + size.height)) drawCircle(Color.White, dot, Offset(x, y))
                }
            }
        }
    }
}
