package app.moreader.feature.reader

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
import androidx.compose.material.icons.filled.Clear
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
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
                            Choice(prefs.font == font, ReaderSettingsTags.font(font), fontLabel(font)) { onChange(prefs.copy(font = font)) }
                        }
                }
            }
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
                SwitchRow(stringResource(R.string.reader_pdf_new), newPdf, ReaderSettingsTags.NEW_PDF, onNewPdf)
                Note(stringResource(R.string.reader_pdf_new_gives))
            }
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
            Icon(Icons.Filled.Clear, contentDescription = lessLabel)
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
    onChange: (Boolean) -> Unit,
) {
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.SpaceBetween) {
        Text(label, Modifier.weight(1f), style = MaterialTheme.typography.bodyLarge)
        Switch(checked = checked, onCheckedChange = onChange, modifier = Modifier.testTag(tag))
    }
}
