package app.moreader.feature.comic

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.List
import androidx.compose.material.icons.filled.Star
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import kotlin.math.roundToInt
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.union

private val THUMB_WIDTH = 48.dp
private val THUMB_HEIGHT = 68.dp

/** The widest thumbnail asked of the server, as the web reader does. */
internal const val THUMBNAIL_MAX_WIDTH_PX = 200

@Composable
internal fun TopBar(
    title: String,
    palette: ComicPalette,
    onBack: () -> Unit,
    onSettings: () -> Unit,
    modifier: Modifier = Modifier,
    /** Null: this comic has no bookmarks. */
    bookmark: BookmarkButton? = null,
    /** Extra buttons before the settings (clippings). */
    actions: @Composable () -> Unit = {},
) {
    Surface(
        modifier.testTag(TAG_TOP_BAR).fillMaxWidth(),
        color = palette.chrome.copy(alpha = 0.96f),
        contentColor = palette.onBackground,
        shadowElevation = 2.dp,
    ) {
        Row(
            Modifier.windowInsetsPadding(WindowInsets.statusBars).padding(horizontal = 4.dp, vertical = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            IconButton(onClick = onBack) {
                Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = stringResource(R.string.comic_back))
            }
            Text(
                title,
                Modifier.weight(1f).padding(horizontal = 4.dp),
                style = MaterialTheme.typography.titleMedium,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            if (bookmark != null) {
                IconButton(onClick = bookmark.onToggle, modifier = Modifier.testTag(TAG_BOOKMARK_TOGGLE)) {
                    Icon(
                        Icons.Filled.Star,
                        contentDescription =
                            stringResource(if (bookmark.marked) R.string.comic_bookmark_remove_here else R.string.comic_bookmark_add),
                        tint = if (bookmark.marked) palette.accent else palette.onBackground.copy(alpha = 0.7f),
                    )
                }
                IconButton(onClick = bookmark.onList, modifier = Modifier.testTag(TAG_BOOKMARK_LIST)) {
                    Icon(Icons.AutoMirrored.Filled.List, contentDescription = stringResource(R.string.comic_bookmarks))
                }
            }
            actions()
            IconButton(onClick = onSettings) {
                Icon(Icons.Filled.Settings, contentDescription = stringResource(R.string.comic_settings))
            }
        }
    }
}

/** The two bookmark buttons of the top bar: add or remove the one on this page, and open the list. */
internal class BookmarkButton(
    val marked: Boolean,
    val onToggle: () -> Unit,
    val onList: () -> Unit,
)

/** The page slider ("12 / 180") and the thumbnails strip. [current] and the jumps are 0-based. */
@Composable
internal fun BottomBar(
    env: ReaderEnv,
    current: Int,
    rtl: Boolean,
    onGoTo: (Int) -> Unit,
    modifier: Modifier = Modifier,
) {
    // The slider goes over the pages there are to turn to; what it says are their numbers.
    val count = env.pages.size
    var dragging by remember { mutableStateOf<Float?>(null) }
    val position = dragging?.roundToInt() ?: (current + 1)
    val shown = (env.pages.getOrNull(position - 1)?.index ?: 0) + 1
    val last = (env.pages.lastOrNull()?.index ?: 0) + 1
    Surface(
        modifier.testTag(TAG_BOTTOM_BAR).fillMaxWidth(),
        color = env.palette.chrome.copy(alpha = 0.96f),
        contentColor = env.palette.onBackground,
        shadowElevation = 2.dp,
    ) {
        Column(Modifier.windowInsetsPadding(WindowInsets.navigationBars).padding(vertical = 8.dp)) {
            Thumbnails(env, current, rtl, onGoTo)
            LocalComicReading.current.timeLeft?.let {
                Text(it, Modifier.align(Alignment.CenterHorizontally), style = MaterialTheme.typography.labelSmall)
            }
            Row(
                Modifier.padding(horizontal = 16.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Text(
                    stringResource(R.string.comic_position, shown, last),
                    style = MaterialTheme.typography.labelLarge,
                )
                if (count > 1) {
                    val pageLabel = stringResource(R.string.comic_page_slider)
                    val said = stringResource(R.string.comic_position, shown, last)
                    // The slider follows the reading direction: right to left it grows leftwards.
                    CompositionLocalProvider(
                        LocalLayoutDirection provides if (rtl) LayoutDirection.Rtl else LayoutDirection.Ltr,
                    ) {
                        Slider(
                            value = position.toFloat(),
                            onValueChange = { dragging = it },
                            onValueChangeFinished = {
                                dragging?.let { onGoTo(it.roundToInt() - 1) }
                                dragging = null
                            },
                            valueRange = 1f..count.toFloat(),
                            modifier =
                                Modifier
                                    .weight(1f)
                                    .semantics {
                                        contentDescription = pageLabel
                                        stateDescription = said
                                    },
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun Thumbnails(env: ReaderEnv, current: Int, rtl: Boolean, onGoTo: (Int) -> Unit) {
    val listState = rememberLazyListState(initialFirstVisibleItemIndex = (current - 2).coerceAtLeast(0))
    LaunchedEffect(current) {
        val first = listState.firstVisibleItemIndex
        val last = listState.layoutInfo.visibleItemsInfo.lastOrNull()?.index ?: first
        if (current !in first..last) listState.scrollToItem((current - 2).coerceAtLeast(0))
    }
    val label = stringResource(R.string.comic_thumbnails)
    // The strip is always laid out left to right; right to left it is reversed, like the pager.
    CompositionLocalProvider(LocalLayoutDirection provides LayoutDirection.Ltr) {
        LazyRow(
            modifier = Modifier.fillMaxWidth().semantics { contentDescription = label },
            state = listState,
            reverseLayout = rtl,
            contentPadding = PaddingValues(horizontal = 12.dp, vertical = 4.dp),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            itemsIndexed(env.pages, key = { _, info -> info.index }) { i, info ->
                val selected = i == current
                val goTo =
                    stringResource(R.string.comic_go_to_page, info.index + 1) +
                        if (info.hidden) ". " + stringResource(R.string.comic_hidden_page) else ""
                Box(
                    Modifier
                        .size(THUMB_WIDTH, THUMB_HEIGHT)
                        .clip(RoundedCornerShape(4.dp))
                        .border(
                            width = if (selected) 2.dp else 1.dp,
                            color = if (selected) env.palette.accent else env.palette.outline.copy(alpha = 0.5f),
                            shape = RoundedCornerShape(4.dp),
                        )
                        .clickable(role = Role.Button, onClickLabel = goTo) { onGoTo(i) }
                        .semantics { contentDescription = goTo },
                ) {
                    PageImage(
                        model = env.source.imageRequest(info.index, THUMBNAIL_MAX_WIDTH_PX),
                        widthPx = THUMBNAIL_MAX_WIDTH_PX,
                        page = info,
                        imageLoader = env.imageLoader,
                        palette = env.palette,
                        contentScale = ContentScale.Crop,
                        modifier = Modifier.size(THUMB_WIDTH, THUMB_HEIGHT).alpha(if (info.hidden) 0.35f else 1f),
                        mayLoad = env.order.settled,
                    )
                }
            }
        }
    }
}

/** The settings, as a card over the bottom of the page. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun SettingsPanel(
    settings: ComicSettings,
    palette: ComicPalette,
    onChange: (ComicSettings) -> Unit,
    onClose: () -> Unit,
    modifier: Modifier = Modifier,
    /** Null: nothing to make these settings the ones of every comic. */
    onUseForAll: (() -> Unit)? = null,
    /** The comic has hidden pages: the switch that shows them is there. */
    anyHidden: Boolean = false,
) {
    Surface(
        // Higher than the screen on most phones: it ends below the status bar, and some of the page stays in sight.
        modifier
            .windowInsetsPadding(WindowInsets.statusBars.union(WindowInsets.displayCutout).only(WindowInsetsSides.Top))
            .padding(top = 40.dp)
            .testTag(TAG_SETTINGS)
            .widthIn(max = 560.dp)
            .fillMaxWidth(),
        color = palette.chrome,
        contentColor = palette.onBackground,
        shape = RoundedCornerShape(topStart = 16.dp, topEnd = 16.dp),
        shadowElevation = 8.dp,
        border = BorderStroke(1.dp, palette.outline.copy(alpha = 0.4f)),
    ) {
        Column(Modifier.windowInsetsPadding(WindowInsets.navigationBars)) {
            // The way out does not scroll away.
            Row(
                Modifier.padding(start = 16.dp, top = 8.dp, end = 16.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    stringResource(R.string.comic_settings),
                    Modifier.weight(1f),
                    style = MaterialTheme.typography.titleMedium,
                )
                IconButton(onClick = onClose) {
                    Icon(Icons.Filled.Close, contentDescription = stringResource(R.string.comic_close))
                }
            }
            Column(
                Modifier
                    .weight(1f, fill = false)
                    .verticalScroll(rememberScrollState())
                    .padding(start = 16.dp, top = 4.dp, end = 16.dp, bottom = 16.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                ChoiceRow(
                    stringResource(R.string.comic_direction),
                    listOf(
                        ReadingDirection.LTR to stringResource(R.string.comic_direction_ltr),
                        ReadingDirection.RTL to stringResource(R.string.comic_direction_rtl),
                        ReadingDirection.WEBTOON to stringResource(R.string.comic_direction_webtoon),
                    ),
                    settings.direction,
                ) { onChange(settings.copy(direction = it)) }
                ChoiceRow(
                    stringResource(R.string.comic_layout),
                    listOf(
                        PageLayout.SINGLE to stringResource(R.string.comic_layout_single),
                        PageLayout.DOUBLE to stringResource(R.string.comic_layout_double),
                        PageLayout.AUTO to stringResource(R.string.comic_layout_auto),
                    ),
                    settings.layout,
                ) { onChange(settings.copy(layout = it)) }
                ChoiceRow(
                    stringResource(R.string.comic_fit),
                    listOf(
                        PageFit.SCREEN to stringResource(R.string.comic_fit_screen),
                        PageFit.WIDTH to stringResource(R.string.comic_fit_width),
                        PageFit.HEIGHT to stringResource(R.string.comic_fit_height),
                        PageFit.ORIGINAL to stringResource(R.string.comic_fit_original),
                    ),
                    settings.fit,
                ) { onChange(settings.copy(fit = it)) }
                // A webtoon is one strip: nothing of it is cut or split.
                if (settings.direction != ReadingDirection.WEBTOON) {
                    Column {
                        SwitchRow(stringResource(R.string.comic_cut_margins), settings.cutMargins) {
                            onChange(settings.copy(cutMargins = it))
                        }
                        SwitchRow(stringResource(R.string.comic_split_wide), settings.splitWide) {
                            onChange(settings.copy(splitWide = it))
                        }
                    }
                }
                ChoiceRow(
                    stringResource(R.string.comic_theme),
                    listOf(
                        ReaderTheme.PAPER to stringResource(R.string.comic_theme_paper),
                        ReaderTheme.SEPIA to stringResource(R.string.comic_theme_sepia),
                        ReaderTheme.NIGHT to stringResource(R.string.comic_theme_night),
                    ),
                    settings.theme,
                ) { onChange(settings.copy(theme = it)) }
                Column {
                    ToneSlider(
                        stringResource(R.string.comic_brightness, settings.brightness),
                        settings.brightness,
                        BRIGHTNESS_MIN..BRIGHTNESS_MAX,
                    ) { onChange(settings.copy(brightness = it)) }
                    ToneSlider(stringResource(R.string.comic_warmth, settings.warmth), settings.warmth, 0..100) {
                        onChange(settings.copy(warmth = it))
                    }
                    SwitchRow(stringResource(R.string.comic_grey), settings.grey) { onChange(settings.copy(grey = it)) }
                }
                SwitchRow(stringResource(R.string.comic_cover_alone), settings.coverAlone) {
                    onChange(settings.copy(coverAlone = it))
                }
                SwitchRow(stringResource(R.string.comic_keep_screen_on), settings.keepScreenOn) {
                    onChange(settings.copy(keepScreenOn = it))
                }
                SwitchRow(stringResource(R.string.comic_volume_keys), settings.volumeKeys) {
                    onChange(settings.copy(volumeKeys = it))
                }
                val reading = LocalComicReading.current
                reading.onShowTimeLeft?.let { set ->
                    SwitchRow(stringResource(R.string.comic_show_time_left), reading.showTimeLeft, set)
                }
                if (anyHidden) {
                    SwitchRow(stringResource(R.string.comic_show_hidden_pages), settings.showHidden) {
                        onChange(settings.copy(showHidden = it))
                    }
                }
                if (onUseForAll != null) {
                    // Said until something is changed again.
                    var used by remember(settings) { mutableStateOf(false) }
                    TextButton(
                        onClick = {
                            used = true
                            onUseForAll()
                        },
                        enabled = !used,
                    ) { Text(stringResource(if (used) R.string.comic_used_for_all else R.string.comic_use_for_all)) }
                }
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun <T> ChoiceRow(
    title: String,
    options: List<Pair<T, String>>,
    selected: T,
    onSelect: (T) -> Unit,
) {
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Text(title, style = MaterialTheme.typography.labelLarge)
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            options.forEach { (value, label) ->
                FilterChip(
                    selected = value == selected,
                    onClick = { onSelect(value) },
                    label = { Text(label) },
                )
            }
        }
    }
}

/** A value in steps of 5; said as it is dragged, stored when let go. */
@Composable
private fun ToneSlider(
    label: String,
    value: Int,
    range: IntRange,
    onChange: (Int) -> Unit,
) {
    var dragging by remember(value) { mutableStateOf<Float?>(null) }
    Column {
        Text(label, style = MaterialTheme.typography.bodyMedium)
        Slider(
            value = dragging ?: value.toFloat(),
            onValueChange = { dragging = it },
            onValueChangeFinished = { dragging?.let { onChange((it / 5).roundToInt() * 5) } },
            valueRange = range.first.toFloat()..range.last.toFloat(),
            modifier = Modifier.semantics { contentDescription = label },
        )
    }
}

@Composable
private fun SwitchRow(label: String, checked: Boolean, onChange: (Boolean) -> Unit) {
    Row(
        Modifier
            .fillMaxWidth()
            .height(48.dp)
            .toggleable(value = checked, role = Role.Switch, onValueChange = onChange),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text(label, Modifier.weight(1f), style = MaterialTheme.typography.bodyMedium)
        Switch(checked = checked, onCheckedChange = null)
    }
}

