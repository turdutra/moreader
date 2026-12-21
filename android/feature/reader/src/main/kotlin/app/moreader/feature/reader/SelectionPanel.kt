package app.moreader.feature.reader

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import androidx.annotation.StringRes
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import app.moreader.feature.reader.marks.HighlightColor
import app.moreader.feature.reader.marks.ReaderSelection

object SelectionTags {
    const val PANEL = "reader-selection-panel"
    const val COPY = "reader-selection-copy"
    const val NOTE = "reader-selection-note"
    const val CLIP = "reader-selection-clip"
    const val LOOKUP = "reader-selection-lookup"
    const val CLOSE = "reader-selection-close"

    fun color(color: HighlightColor) = "reader-selection-${color.wire}"
}

@get:StringRes
internal val HighlightColor.label: Int
    get() =
        when (this) {
            HighlightColor.Yellow -> R.string.reader_color_yellow
            HighlightColor.Green -> R.string.reader_color_green
            HighlightColor.Blue -> R.string.reader_color_blue
            HighlightColor.Pink -> R.string.reader_color_pink
            HighlightColor.Purple -> R.string.reader_color_purple
        }

internal val HighlightColor.swatch: Color get() = Color(rgb).copy(alpha = 1f)

/** Round colour buttons; [selected] is ringed. */
@Composable
internal fun ColorRow(
    selected: HighlightColor?,
    tag: (HighlightColor) -> String,
    onPick: (HighlightColor) -> Unit,
    modifier: Modifier = Modifier,
) {
    Row(modifier, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
        for (color in HighlightColor.entries) {
            val description = stringResource(R.string.reader_select_highlight, stringResource(color.label))
            Box(
                Modifier
                    .size(44.dp)
                    .clickable { onPick(color) }
                    .testTag(tag(color))
                    .semantics { contentDescription = description },
                contentAlignment = Alignment.Center,
            ) {
                Box(
                    Modifier
                        .size(28.dp)
                        .background(color.swatch, CircleShape)
                        .border(
                            if (color == selected) 3.dp else 1.dp,
                            MaterialTheme.colorScheme.onSurface.copy(alpha = if (color == selected) 1f else 0.3f),
                            CircleShape,
                        ),
                )
            }
        }
    }
}

/**
 * What appears over the page while text is selected: highlight colours, note, copy and the dictionary and
 * translation of exactly the selection ([lookup], the app's). It is not a modal sheet: the selection handles stay
 * usable and the content follows them.
 */
@Composable
internal fun SelectionPanel(
    selection: ReaderSelection,
    language: String?,
    onHighlight: ((HighlightColor) -> Unit)?,
    onNote: (() -> Unit)?,
    onClose: () -> Unit,
    modifier: Modifier = Modifier,
    lookup: (@Composable (text: String, language: String?) -> Unit)? = null,
    /** "Save as clipping". */
    onClip: (() -> Unit)? = null,
) {
    val context = LocalContext.current
    var showLookup by remember { mutableStateOf(true) }
    Surface(
        modifier.fillMaxWidth().testTag(SelectionTags.PANEL),
        color = MaterialTheme.colorScheme.surface,
        shadowElevation = 6.dp,
        tonalElevation = 2.dp,
    ) {
        Column(Modifier.padding(horizontal = 12.dp, vertical = 4.dp)) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                if (onHighlight !=
                    null
                ) {
                    ColorRow(null, SelectionTags::color, onHighlight, Modifier.weight(1f))
                } else {
                    Box(Modifier.weight(1f))
                }
                IconButton(onClick = onClose, modifier = Modifier.testTag(SelectionTags.CLOSE)) {
                    Icon(Icons.Filled.Close, contentDescription = stringResource(R.string.reader_select_close))
                }
            }
            if (onClip != null) {
                TextButton(onClick = onClip, modifier = Modifier.testTag(SelectionTags.CLIP)) {
                    Text(stringResource(R.string.reader_clip))
                }
            }
            Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                if (onNote != null) {
                    TextButton(onClick = onNote, modifier = Modifier.testTag(SelectionTags.NOTE)) {
                        Text(stringResource(R.string.reader_select_note))
                    }
                }
                TextButton(onClick = { copy(context, selection.text) }, modifier = Modifier.testTag(SelectionTags.COPY)) {
                    Text(stringResource(R.string.reader_select_copy))
                }
                if (lookup != null) {
                    TextButton(onClick = { showLookup = !showLookup }, modifier = Modifier.testTag(SelectionTags.LOOKUP)) {
                        Text(stringResource(R.string.reader_select_lookup))
                    }
                }
            }
            if (lookup != null && showLookup) {
                Column(Modifier.fillMaxWidth().heightIn(max = 260.dp).verticalScroll(rememberScrollState())) {
                    lookup(selection.text, language)
                }
            }
        }
    }
}

private fun copy(
    context: Context,
    text: String,
) {
    context.getSystemService(ClipboardManager::class.java)?.setPrimaryClip(ClipData.newPlainText(null, text))
}
