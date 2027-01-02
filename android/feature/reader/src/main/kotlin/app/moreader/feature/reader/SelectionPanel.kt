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
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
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
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.collapse
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.expand
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import app.moreader.feature.reader.marks.HighlightColor
import app.moreader.feature.reader.marks.ReaderSelection

/**
 * The app's side of the popup's two buttons (ADR 0020), "Look up" and "Translate": [panel] is what one of them opens,
 * [canTranslate] whether there is a "Translate" for a book in this language, [canLookUp] whether the selection is
 * short enough for "Look up".
 */
class SelectionLookup(
    val canTranslate: @Composable (language: String?) -> Boolean = { true },
    val canLookUp: (text: String, language: String?) -> Boolean = { _, _ -> true },
    /** "Look up" was opened on this selection: the app may keep the word (ADR 0039). */
    val looked: (selection: ReaderSelection, language: String?) -> Unit = { _, _ -> },
    val panel: @Composable (translate: Boolean, text: String, language: String?) -> Unit,
)

object SelectionTags {
    const val PANEL = "reader-selection-panel"
    const val COPY = "reader-selection-copy"
    const val NOTE = "reader-selection-note"
    const val CLIP = "reader-selection-clip"
    const val LOOKUP = "reader-selection-lookup"
    const val TRANSLATE = "reader-selection-translate"
    const val CLOSE = "reader-selection-close"
    const val LISTEN = "reader-selection-listen"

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
 * What appears over the page while text is selected: highlight colours, note, copy, "Look up" and
 * "Translate" ([lookup], the app's). Nothing is opened before a button is pressed, one of the two at a time, and
 * another selection starts closed. It is not a modal sheet: the selection handles stay
 * usable and the content follows them.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun SelectionPanel(
    selection: ReaderSelection,
    language: String?,
    onHighlight: ((HighlightColor) -> Unit)?,
    onNote: (() -> Unit)?,
    onClose: () -> Unit,
    modifier: Modifier = Modifier,
    lookup: SelectionLookup? = null,
    /** "Save as clipping". */
    onClip: (() -> Unit)? = null,
    onListenFrom: (() -> Unit)? = null,
) {
    val context = LocalContext.current
    // False: "Look up" is open; true: "Translate".
    var open by remember(selection.text, selection.locator) { mutableStateOf<Boolean?>(null) }
    val translatable = lookup?.canTranslate?.invoke(language) == true
    val short = lookup?.canLookUp?.invoke(selection.text, language) == true
    // Short enough on a small phone that the page and its selection stay in view.
    val tallest = minOf(260, LocalConfiguration.current.screenHeightDp * 35 / 100).dp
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
            if (onListenFrom != null) {
                TextButton(onClick = onListenFrom, modifier = Modifier.testTag(SelectionTags.LISTEN)) {
                    Text(stringResource(R.string.reader_voice_from_here))
                }
            }
            val shown = open?.takeIf { if (it) translatable else short }
            val result: @Composable () -> Unit = {
                if (lookup != null && shown != null) {
                    key(shown) {
                        Column(Modifier.fillMaxWidth().heightIn(max = tallest).verticalScroll(rememberScrollState())) {
                            lookup.panel(shown, selection.text, language)
                        }
                    }
                }
            }
            // At the foot of the screen the popup grows upwards: the result opens above the buttons, so that the
            // pressed one stays under the finger.
            val upwards = !selection.lowerHalf
            if (upwards) result()
            FlowRow(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                if (onNote != null) {
                    TextButton(onClick = onNote, modifier = Modifier.testTag(SelectionTags.NOTE)) {
                        Text(stringResource(R.string.reader_select_note))
                    }
                }
                TextButton(onClick = { copy(context, selection.text) }, modifier = Modifier.testTag(SelectionTags.COPY)) {
                    Text(stringResource(R.string.reader_select_copy))
                }
                if (lookup != null) {
                    if (short) {
                        Toggle(R.string.reader_select_lookup, open == false, SelectionTags.LOOKUP) {
                            if (open != false) lookup.looked(selection, language)
                            open = if (open == false) null else false
                        }
                    }
                    if (translatable) {
                        Toggle(R.string.reader_select_translate, open == true, SelectionTags.TRANSLATE) {
                            open = if (open == true) null else true
                        }
                    }
                }
            }
            if (!upwards) result()
        }
    }
}

/** A button that opens its result, and says to TalkBack whether it is open. */
@Composable
private fun Toggle(
    @StringRes label: Int,
    open: Boolean,
    tag: String,
    onToggle: () -> Unit,
) {
    val toggle = {
        onToggle()
        true
    }
    val state = Modifier.testTag(tag).semantics { if (open) collapse(action = toggle) else expand(action = toggle) }
    if (open) {
        FilledTonalButton(onClick = onToggle, modifier = state) { Text(stringResource(label)) }
    } else {
        TextButton(onClick = onToggle, modifier = state) { Text(stringResource(label)) }
    }
}

private fun copy(
    context: Context,
    text: String,
) {
    context.getSystemService(ClipboardManager::class.java)?.setPrimaryClip(ClipData.newPlainText(null, text))
}
