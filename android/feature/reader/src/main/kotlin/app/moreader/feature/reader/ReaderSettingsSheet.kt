package app.moreader.feature.reader

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.materialIcon
import androidx.compose.material.icons.materialPath
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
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
import app.moreader.feature.reader.prefs.PageMargins
import app.moreader.feature.reader.prefs.ReaderFont
import app.moreader.feature.reader.prefs.ReaderPrefs
import app.moreader.feature.reader.prefs.ReaderTheme
import app.moreader.feature.reader.prefs.ReadingFlow

/** Test tags of the settings sheet. */
object ReaderSettingsTags {
    const val SHEET = "reader-settings"
    const val FONT_LARGER = "reader-font-larger"
    const val FONT_SMALLER = "reader-font-smaller"
    const val PUBLISHER_STYLES = "reader-publisher-styles"
    const val TIME_LEFT = "reader-settings-time-left"
    const val KEEP_SCREEN_ON = "reader-keep-screen-on"
    const val JUSTIFIED = "reader-justified"
    const val THIS_BOOK = "reader-this-book"
    const val VOLUME_KEYS = "reader-volume-keys"
    const val ADD_FONT = "reader-add-font"
    const val DELETE_FONT = "reader-delete-font"

    fun ownFont(id: String) = "reader-own-font-$id"

    const val NEW_PDF = "reader-new-pdf"

    fun theme(theme: ReaderTheme) = "reader-theme-$theme"

    fun font(font: ReaderFont) = "reader-font-$font"

    fun flow(flow: ReadingFlow) = "reader-flow-$flow"
}

/**
 * The reading settings. What does not apply to the open book is hidden or disabled with a reason:
 * a PDF keeps its pages (only paging and the screen setting matter), a fixed-layout EPUB keeps its
 * layout, and line spacing needs the book's own styles off (Readium's rule for EPUB).
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun ReaderSettingsContent(
    prefs: ReaderPrefs,
    format: BookFormat,
    fixedLayout: Boolean,
    onChange: (ReaderPrefs) -> Unit,
    modifier: Modifier = Modifier,
    /** The user's own fonts, offered after the ones that are there. */
    ownFonts: OwnFonts? = null,
    /** "Only for this book"; null: not offered. */
    onlyThisBook: Boolean? = null,
    onOnlyThisBook: (Boolean) -> Unit = {},
    /** For a PDF on a phone that can run the new view: whether it is used. Null: there is no choice. */
    newPdf: Boolean? = null,
    onNewPdf: (Boolean) -> Unit = {},
) {
    val typography = format.isReflowable && !fixedLayout
    Column(
        modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp, vertical = 8.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        if (format == BookFormat.Pdf) {
            Note(stringResource(if (newPdf == true) R.string.reader_pdf_new_note else R.string.reader_pdf_note))
        } else if (fixedLayout) {
            Note(stringResource(R.string.reader_fixed_layout_note))
        }
        if (typography) {
            if (onlyThisBook != null) {
                SwitchRow(
                    stringResource(R.string.reader_only_this_book),
                    onlyThisBook,
                    ReaderSettingsTags.THIS_BOOK,
                    onChange = onOnlyThisBook,
                )
            }
            Section(stringResource(R.string.reader_theme)) {
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    ReaderTheme.entries.forEach { theme ->
                        Choice(
                            prefs.theme == theme,
                            ReaderSettingsTags.theme(theme),
                            themeLabel(theme),
                        ) { onChange(prefs.copy(theme = theme)) }
                    }
                }
            }
            Section(stringResource(R.string.reader_font_size)) {
                Stepper(
                    value = stringResource(R.string.reader_font_size_value, prefs.fontPercent),
                    onLess = { onChange(prefs.copy(fontPercent = prefs.fontPercent - ReaderPrefs.FONT_PERCENT_STEP)) },
                    onMore = { onChange(prefs.copy(fontPercent = prefs.fontPercent + ReaderPrefs.FONT_PERCENT_STEP)) },
                    lessLabel = stringResource(R.string.reader_font_smaller),
                    moreLabel = stringResource(R.string.reader_font_larger),
                    lessTag = ReaderSettingsTags.FONT_SMALLER,
                    moreTag = ReaderSettingsTags.FONT_LARGER,
                    canLess = prefs.fontPercent > ReaderPrefs.FONT_PERCENT_MIN,
                    canMore = prefs.fontPercent < ReaderPrefs.FONT_PERCENT_MAX,
                )
            }
            Section(stringResource(R.string.reader_font)) {
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    // The dyslexia-friendly font ships with Readium (EPUB); the WebView reader has none.
                    ReaderFont.entries
                        .filter { it != ReaderFont.Dyslexic || format == BookFormat.Epub }
                        .forEach { font ->
                            val chosen = prefs.font == font && ownFonts?.fonts?.none { it.id == prefs.ownFont } != false
                            Choice(chosen, ReaderSettingsTags.font(font), fontLabel(font)) {
                                onChange(prefs.copy(font = font, ownFont = null))
                            }
                        }
                    ownFonts?.fonts?.forEach { font ->
                        Choice(prefs.ownFont == font.id, ReaderSettingsTags.ownFont(font.id), font.name) {
                            onChange(prefs.copy(ownFont = font.id))
                        }
                    }
                }
                ownFonts?.let { OwnFontActions(it, prefs.ownFont) }
            }
            val justifyApplies = format != BookFormat.Epub || !prefs.publisherStyles
            SwitchRow(
                stringResource(R.string.reader_justified),
                prefs.justified && justifyApplies,
                ReaderSettingsTags.JUSTIFIED,
                enabled = justifyApplies,
            ) { onChange(prefs.copy(justified = it)) }
            if (!justifyApplies) Note(stringResource(R.string.reader_justified_needs_own_styles))
            val lineHeightApplies = format != BookFormat.Epub || !prefs.publisherStyles
            Section(stringResource(R.string.reader_line_height)) {
                Stepper(
                    value = stringResource(R.string.reader_line_height_value, prefs.lineHeight),
                    onLess = { onChange(prefs.copy(lineHeight = prefs.lineHeight - ReaderPrefs.LINE_HEIGHT_STEP)) },
                    onMore = { onChange(prefs.copy(lineHeight = prefs.lineHeight + ReaderPrefs.LINE_HEIGHT_STEP)) },
                    lessLabel = stringResource(R.string.reader_line_height_less),
                    moreLabel = stringResource(R.string.reader_line_height_more),
                    lessTag = "reader-line-less",
                    moreTag = "reader-line-more",
                    canLess = lineHeightApplies && prefs.lineHeight > ReaderPrefs.LINE_HEIGHT_MIN + 0.001,
                    canMore = lineHeightApplies && prefs.lineHeight < ReaderPrefs.LINE_HEIGHT_MAX - 0.001,
                )
                if (!lineHeightApplies) Note(stringResource(R.string.reader_line_height_needs_own_styles))
            }
            Section(stringResource(R.string.reader_margins)) {
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    PageMargins.entries.forEach { margins ->
                        Choice(
                            prefs.margins == margins,
                            "reader-margins-$margins",
                            marginsLabel(margins),
                        ) { onChange(prefs.copy(margins = margins)) }
                    }
                }
            }
        }
        // The new PDF view only scrolls.
        if (newPdf != true) {
            Section(stringResource(R.string.reader_flow)) {
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    ReadingFlow.entries.forEach { flow ->
                        Choice(prefs.flow == flow, ReaderSettingsTags.flow(flow), flowLabel(flow)) { onChange(prefs.copy(flow = flow)) }
                    }
                }
            }
        }
        if (format == BookFormat.Epub && typography) {
            SwitchRow(
                stringResource(R.string.reader_publisher_styles),
                prefs.publisherStyles,
                ReaderSettingsTags.PUBLISHER_STYLES,
            ) { onChange(prefs.copy(publisherStyles = it)) }
        }
        if (newPdf != null) {
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                SwitchRow(stringResource(R.string.reader_pdf_new), newPdf, ReaderSettingsTags.NEW_PDF, onChange = onNewPdf)
                Note(stringResource(R.string.reader_pdf_new_gives))
            }
        }
        SwitchRow(stringResource(R.string.reader_volume_keys), prefs.volumeKeys, ReaderSettingsTags.VOLUME_KEYS) {
            onChange(prefs.copy(volumeKeys = it))
        }
        SwitchRow(stringResource(R.string.reader_keep_screen_on), prefs.keepScreenOn, ReaderSettingsTags.KEEP_SCREEN_ON) {
            onChange(prefs.copy(keepScreenOn = it))
        }
        SwitchRow(stringResource(R.string.reader_show_time_left), prefs.showTimeLeft, ReaderSettingsTags.TIME_LEFT) {
            onChange(prefs.copy(showTimeLeft = it))
        }
    }
}

@Composable
private fun themeLabel(theme: ReaderTheme) =
    stringResource(
        when (theme) {
            ReaderTheme.Auto -> R.string.reader_theme_auto
            ReaderTheme.Paper -> R.string.reader_theme_paper
            ReaderTheme.Sepia -> R.string.reader_theme_sepia
            ReaderTheme.Night -> R.string.reader_theme_night
        },
    )

@Composable
private fun fontLabel(font: ReaderFont) =
    stringResource(
        when (font) {
            ReaderFont.Publisher -> R.string.reader_font_publisher
            ReaderFont.Serif -> R.string.reader_font_serif
            ReaderFont.SansSerif -> R.string.reader_font_sans
            ReaderFont.Dyslexic -> R.string.reader_font_dyslexic
        },
    )

@Composable
private fun marginsLabel(margins: PageMargins) =
    stringResource(
        when (margins) {
            PageMargins.Narrow -> R.string.reader_margins_narrow
            PageMargins.Normal -> R.string.reader_margins_normal
            PageMargins.Wide -> R.string.reader_margins_wide
        },
    )

@Composable
private fun flowLabel(flow: ReadingFlow) =
    stringResource(if (flow == ReadingFlow.Scrolled) R.string.reader_flow_scrolled else R.string.reader_flow_paginated)

@Composable
private fun Section(
    title: String,
    content: @Composable () -> Unit,
) {
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Text(title, style = MaterialTheme.typography.titleSmall)
        content()
    }
}

@Composable
private fun Note(text: String) {
    Text(text, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
}

@Composable
private fun Choice(
    selected: Boolean,
    tag: String,
    label: String,
    onClick: () -> Unit,
) {
    FilterChip(selected = selected, onClick = onClick, label = { Text(label) }, modifier = Modifier.testTag(tag))
}

/** Not among the icons that come with Compose. */
private val Minus =
    materialIcon("Reader.Minus") {
        materialPath {
            moveTo(19f, 13f)
            horizontalLineTo(5f)
            verticalLineTo(11f)
            horizontalLineTo(19f)
            close()
        }
    }

@Composable
private fun Stepper(
    value: String,
    onLess: () -> Unit,
    onMore: () -> Unit,
    lessLabel: String,
    moreLabel: String,
    lessTag: String,
    moreTag: String,
    canLess: Boolean,
    canMore: Boolean,
) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        IconButton(onClick = onLess, enabled = canLess, modifier = Modifier.testTag(lessTag)) {
            Icon(Minus, contentDescription = lessLabel)
        }
        Text(value, style = MaterialTheme.typography.titleMedium)
        IconButton(onClick = onMore, enabled = canMore, modifier = Modifier.testTag(moreTag)) {
            Icon(Icons.Filled.Add, contentDescription = moreLabel)
        }
    }
}

@Composable
private fun SwitchRow(
    label: String,
    checked: Boolean,
    tag: String,
    enabled: Boolean = true,
    onChange: (Boolean) -> Unit,
) {
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.SpaceBetween) {
        Text(label, Modifier.weight(1f), style = MaterialTheme.typography.bodyLarge)
        Switch(checked = checked, onCheckedChange = onChange, enabled = enabled, modifier = Modifier.testTag(tag))
    }
}

/** "Add font" (through the system's file picker) and deleting the chosen one. */
@Composable
private fun OwnFontActions(
    own: OwnFonts,
    chosen: String?,
) {
    val add = own.onAdd
    val delete = own.onDelete
    val selected = own.fonts.firstOrNull { it.id == chosen }
    var asking by remember(chosen) { mutableStateOf(false) }
    Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
        if (add != null) {
            val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri -> uri?.let(add) }
            TextButton(
                // Phones name font files in many ways, or not at all: the app checks what was picked.
                onClick = { picker.launch(arrayOf("*/*")) },
                modifier = Modifier.testTag(ReaderSettingsTags.ADD_FONT),
            ) { Text(stringResource(R.string.reader_font_add)) }
        }
        if (delete != null && selected != null) {
            TextButton(onClick = { asking = true }, modifier = Modifier.testTag(ReaderSettingsTags.DELETE_FONT)) {
                Text(stringResource(R.string.reader_font_delete, selected.name))
            }
        }
    }
    own.problem?.let { Note(it) }
    if (asking && selected != null && delete != null) {
        AlertDialog(
            onDismissRequest = { asking = false },
            title = { Text(stringResource(R.string.reader_font_delete, selected.name)) },
            text = { Text(stringResource(R.string.reader_font_delete_body)) },
            confirmButton = {
                TextButton(onClick = {
                    asking = false
                    delete(selected)
                }) { Text(stringResource(R.string.reader_delete)) }
            },
            dismissButton = { TextButton(onClick = { asking = false }) { Text(stringResource(R.string.reader_cancel)) } },
        )
    }
}
