package app.moreader.feature.comic

import android.app.ActivityManager
import androidx.activity.compose.BackHandler
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.ButtonDefaults
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.focusable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.isShiftPressed
import androidx.compose.ui.input.key.nativeKeyCode
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import app.moreader.marks.mark
import coil3.ImageLoader
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch

private sealed interface PagesState {
    data object Loading : PagesState

    data object Failed : PagesState

    data class Ready(val pages: List<PageInfo>) : PagesState
}

/**
 * The comic and manga reader (ADR 0012). It opens [source], shows it as [settings] ask (paged,
 * double-page spreads or webtoon, left to right or right to left) and reports where the reader is.
 *
 * - [startPage] is 1-based, like the `page` of the progress locator; it is clamped into range.
 * - [onPageChanged] gets the 1-based page and the page count each time the reader moves to
 *   another page. Opening the comic does not call it, so the saved position is not overwritten
 *   before the reader acts. Debouncing and saving are the app's job (see [PageReporter]). In a
 *   double-page spread the page is the last of the two in reading order.
 * - [onSettingsChanged] gets the new settings when the reader changes them in its panel; the app
 *   stores them (per series) and passes them back in.
 * - When both [nextLabel] (for example "Vol. 3") and [onNext] are given, a "Next: Vol. 3" card
 *   follows the last page.
 * - [imageLoader] loads the pages; it must send the app's authentication.
 * - [title] is shown in the top bar.
 * - [bookmarks]: a star in the top bar marks the current page (a second tap removes it) and a list button opens the
 *   bookmarked pages. The reader stores nothing: [ComicBookmarks.onToggle] is the app's job (ADR 0014).
 */
@Composable
fun ComicReader(
    source: PageSource,
    settings: ComicSettings,
    startPage: Int,
    onPageChanged: (page: Int, pages: Int) -> Unit,
    onSettingsChanged: (ComicSettings) -> Unit,
    onExit: () -> Unit,
    nextLabel: String?,
    onNext: (() -> Unit)?,
    imageLoader: ImageLoader,
    modifier: Modifier = Modifier,
    title: String = "",
    /** The bookmarks of this comic and how to change them; null hides the bookmark buttons. */
    bookmarks: ComicBookmarks? = null,
    /** Saving pages and regions; null offers none. */
    clips: ComicClips? = null,
    /** An image of a page is on screen (called for each). */
    onPageShown: () -> Unit = {},
    /** Makes these settings the ones every comic starts with; null offers no such thing. */
    onUseForAll: ((ComicSettings) -> Unit)? = null,
) {
    val palette = settings.theme.palette()
    MaterialTheme(colorScheme = palette.colorScheme()) {
        var attempt by remember { mutableIntStateOf(0) }
        val state by produceState<PagesState>(PagesState.Loading, source, attempt) {
            value = PagesState.Loading
            value =
                try {
                    PagesState.Ready(source.pages())
                } catch (e: CancellationException) {
                    throw e
                } catch (_: Exception) {
                    PagesState.Failed
                }
            val shown = (value as? PagesState.Ready)?.pages ?: return@produceState
            source.confirmed()?.let { real -> if (!real.looksLike(shown)) value = PagesState.Ready(real) }
        }
        Box(modifier.fillMaxSize().background(palette.background).testTag(TAG_READER)) {
            when (val s = state) {
                PagesState.Loading ->
                    Message(palette, stringResource(R.string.comic_loading), onExit = onExit, loading = true)
                PagesState.Failed ->
                    Message(
                        palette,
                        stringResource(R.string.comic_load_failed),
                        onExit = onExit,
                        onRetry = { attempt += 1 },
                    )
                is PagesState.Ready ->
                    if (s.pages.isEmpty()) {
                        Message(palette, stringResource(R.string.comic_no_pages), onExit = onExit)
                    } else {
                        ReaderScaffold(
                            pages = s.pages,
                            source = source,
                            settings = settings,
                            startPage = startPage,
                            onPageChanged = onPageChanged,
                            onSettingsChanged = onSettingsChanged,
                            onExit = onExit,
                            end = if (nextLabel != null && onNext != null) EndCardData(nextLabel, onNext) else null,
                            imageLoader = imageLoader,
                            title = title,
                            palette = palette,
                            bookmarks = bookmarks,
                            clips = clips,
                            onPageShown = onPageShown,
                            onUseForAll = onUseForAll,
                        )
                    }
            }
        }
    }
}

/** Whether the reader would show the same: as many pages of the same shapes. */
private fun List<PageInfo>.looksLike(other: List<PageInfo>): Boolean =
    size == other.size && indices.all { this[it].copy(name = "") == other[it].copy(name = "") }

@Composable
private fun Message(
    palette: ComicPalette,
    text: String,
    onExit: () -> Unit,
    loading: Boolean = false,
    onRetry: (() -> Unit)? = null,
) {
    Column(
        Modifier.fillMaxSize().padding(32.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp, Alignment.CenterVertically),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        if (loading) CircularProgressIndicator(color = palette.accent)
        Text(text, color = palette.onBackground, textAlign = TextAlign.Center)
        if (onRetry != null) Button(onClick = onRetry) { Text(stringResource(R.string.comic_retry)) }
        if (!loading) Button(onClick = onExit) { Text(stringResource(R.string.comic_back)) }
    }
}

@Composable
private fun ReaderScaffold(
    pages: List<PageInfo>,
    source: PageSource,
    settings: ComicSettings,
    startPage: Int,
    onPageChanged: (Int, Int) -> Unit,
    onSettingsChanged: (ComicSettings) -> Unit,
    onExit: () -> Unit,
    end: EndCardData?,
    imageLoader: ImageLoader,
    title: String,
    palette: ComicPalette,
    bookmarks: ComicBookmarks?,
    clips: ComicClips?,
    onPageShown: () -> Unit,
    onUseForAll: ((ComicSettings) -> Unit)?,
) {
    val count = pages.size
    // The page the reader is on (0-based). Survives rotation and a change of mode.
    var kept by rememberSaveable { mutableIntStateOf((startPage - 1).coerceIn(0, count - 1)) }
    // What was kept can be of a longer file: the comic may have been replaced since the app was closed.
    val current = kept.coerceIn(0, count - 1)
    var chrome by rememberSaveable { mutableStateOf(true) }
    var showSettings by rememberSaveable { mutableStateOf(false) }
    var showBookmarks by rememberSaveable { mutableStateOf(false) }
    val latestPageChanged by rememberUpdatedState(onPageChanged)
    val natural = remember(source) { mutableStateMapOf<Int, IntSize>() }
    val order = remember(source) { LoadOrder() }
    val looks = remember(source) { mutableStateMapOf<Int, PageLook>() }
    val context = LocalContext.current
    val tallLimit =
        remember {
            context.getSystemService(ActivityManager::class.java).let { tallLimitBytes(it.memoryClass, it.isLowRamDevice) }
        }
    val tone =
        remember(settings.brightness, settings.warmth, settings.grey) {
            toneMatrix(settings.brightness, settings.warmth, settings.grey)
        }
    val latestShown by rememberUpdatedState(onPageShown)
    val density = LocalDensity.current.density

    val moved: (Int) -> Unit = { page ->
        val p = page.coerceIn(0, count - 1)
        if (p != kept.coerceIn(0, count - 1)) {
            mark { "comic.at page=${p + 1}" }
            kept = p
            latestPageChanged(p + 1, count)
        }
    }

    SystemBarsEffect(hidden = !chrome, keepScreenOn = settings.keepScreenOn)
    BackHandler(enabled = showSettings || showBookmarks) {
        showSettings = false
        showBookmarks = false
    }

    BoxWithConstraints(Modifier.fillMaxSize()) {
        val widthDp = maxWidth.value
        val heightDp = maxHeight.value
        val mode = effectiveMode(settings, widthDp, heightDp)
        val rtl = settings.direction == ReadingDirection.RTL
        val env =
            run {
                // Borders stay in a webtoon, whose pages are one strip; halves are for one page at a time.
                val cut = settings.cutMargins && mode != ReaderMode.WEBTOON
                val split = settings.splitWide && mode == ReaderMode.SINGLE
                remember(
                    listOf(pages, source, imageLoader, palette, settings.fit, density, widthDp, heightDp),
                    listOf(clips?.outline, cut, split, rtl, tone),
                ) {
                    ReaderEnv(
                        pages, source, imageLoader, palette, settings.fit, density, widthDp, heightDp, natural, clips?.outline,
                        order,
                        onPageShown = { latestShown() },
                        cut = cut,
                        split = split,
                        rtl = rtl,
                        tone = tone,
                        tallLimit = tallLimit,
                        looks = looks,
                    )
                }
            }
        // A new pager (or list) per mode, direction, pairing and number of pages, opened on the page the reader is on.
        key(mode, rtl, settings.coverAlone, settings.splitWide, count) {
            ReaderBody(
                env = env,
                mode = mode,
                rtl = rtl,
                settings = settings,
                current = current,
                onMoved = moved,
                end = end,
                title = title,
                chrome = chrome,
                onChromeChange = {
                    chrome = it
                    if (!it) {
                        showSettings = false
                        showBookmarks = false
                    }
                },
                showSettings = showSettings,
                onShowSettings = {
                    showSettings = it
                    if (it) showBookmarks = false
                },
                bookmarks = bookmarks,
                clips = clips,
                showBookmarks = showBookmarks,
                onShowBookmarks = {
                    showBookmarks = it
                    if (it) showSettings = false
                },
                onSettingsChanged = onSettingsChanged,
                onUseForAll = onUseForAll,
                onExit = onExit,
            )
        }
    }
}

@Composable
private fun ReaderBody(
    env: ReaderEnv,
    mode: ReaderMode,
    rtl: Boolean,
    settings: ComicSettings,
    current: Int,
    onMoved: (Int) -> Unit,
    end: EndCardData?,
    title: String,
    chrome: Boolean,
    onChromeChange: (Boolean) -> Unit,
    showSettings: Boolean,
    onShowSettings: (Boolean) -> Unit,
    onSettingsChanged: (ComicSettings) -> Unit,
    onExit: () -> Unit,
    bookmarks: ComicBookmarks?,
    clips: ComicClips?,
    showBookmarks: Boolean,
    onShowBookmarks: (Boolean) -> Unit,
    onUseForAll: ((ComicSettings) -> Unit)?,
) {
    val count = env.pages.size
    val nav = remember { PageNav() }
    val reducedMotion = rememberReducedMotion()
    val palette = env.palette
    val webtoon = mode == ReaderMode.WEBTOON
    val spreads by
        remember(count, mode, settings.coverAlone, env) {
            derivedStateOf {
                buildSpreads(
                    count,
                    mode == ReaderMode.DOUBLE,
                    settings.coverAlone,
                    isWide = { env.pages[it].isLandscape },
                    split = env::splits,
                )
            }
        }
    val startSpread =
        remember {
            val at = spreadIndexOf(spreads, current)
            // Opened at a clipping that is in the half read second.
            val region = env.outline?.takeIf { it.page == env.pages[current].index }
            val second =
                region != null && halfOf(spreads, at) == 0 &&
                    isInSecondHalf(PageBox(region.x, region.y, region.width, region.height), PageBox.WHOLE, rtl)
            if (second) at + 1 else at
        }
    val reading by rememberUpdatedState(LocalComicReading.current)
    LaunchedEffect(current, spreads, webtoon) {
        val onScreen = if (webtoon) null else spreads.getOrNull(spreadIndexOf(spreads, current))
        reading.onScreen((onScreen?.first() ?: current) + 1, (onScreen?.last() ?: current) + 1, count)
    }
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { runCatching { focus.requestFocus() } }

    // Fetch the next pages (and the one before) at the width they will be shown at, after the one on screen.
    val ledger = remember(env) { PreloadLedger() }
    val context = LocalContext.current
    LaunchedEffect(env, spreads, current, webtoon) {
        val onScreen = if (webtoon) listOf(current) else spreads.getOrNull(spreadIndexOf(spreads, current)).orEmpty()
        snapshotFlow { env.order.here(onScreen) }.first { it }
        var next: Job? = null
        val plan =
            if (webtoon) {
                preloadPages(buildSpreads(count, double = false), current)
            } else {
                preloadPages(spreads, spreadIndexOf(spreads, current))
            }
        for (page in plan) {
            val width = if (webtoon) env.webtoonWidth() else env.widthFor(page, spreads.firstOrNull { page in it }?.size ?: 1)
            if (ledger.markNew(page, width)) {
                // A tall page is only brought to the disk: decoded ahead it would be too large to keep.
                val tall = env.tallLimit > 0 && env.pages[page].aspectRatio?.let { it <= 1f / 3 } == true
                // The same request as the one that shows it, or a scaled-down copy would be found in the memory cache.
                val request = pageRequest(context, env.model(page, width), width, env.pages[page], tallLimit = env.tallLimit)
                val asked = env.imageLoader.enqueue(if (tall) request.fetchOnly() else request)
                if (next == null) next = asked.job
                // A neighbour is ready to be shown as it will be shown: borders and halves are known.
                if (!tall) {
                    launch {
                        asked.job.await()
                        env.look(context, page, width)
                    }
                }
            }
        }
        next?.join()
        env.order.settled = true
    }

    val shownDescription = shownDescription(spreads, current, count, webtoon)
    val previousLabel = stringResource(R.string.comic_previous_page)
    val nextLabel = stringResource(R.string.comic_next_page)

    Box(
        Modifier
            .fillMaxSize()
            .testTag(TAG_BODY)
            .semantics {
                stateDescription = shownDescription
                liveRegion = LiveRegionMode.Polite
                customActions =
                    listOf(
                        CustomAccessibilityAction(nextLabel) { nav.next(); true },
                        CustomAccessibilityAction(previousLabel) { nav.previous(); true },
                    )
            }
            .focusRequester(focus)
            .focusable()
            .onPreviewKeyEvent { event ->
                if (event.type != KeyEventType.KeyDown) return@onPreviewKeyEvent false
                val command =
                    keyCommand(event.key.nativeKeyCode, event.isShiftPressed, rtl, webtoon, settings.volumeKeys)
                        ?: return@onPreviewKeyEvent false
                when (command) {
                    ReaderCommand.NEXT -> nav.next()
                    ReaderCommand.PREVIOUS -> nav.previous()
                    ReaderCommand.FIRST -> nav.goTo(0)
                    ReaderCommand.LAST -> nav.goTo(count - 1)
                }
                true
            },
    ) {
        // Pages are laid out left to right whatever the system language: right to left is ours.
        CompositionLocalProvider(LocalLayoutDirection provides LayoutDirection.Ltr) {
            if (webtoon) {
                WebtoonReader(
                    env = env,
                    startPage = current,
                    nav = nav,
                    reducedMotion = reducedMotion,
                    endCard = end,
                    onMoved = onMoved,
                    onTap = { onChromeChange(!chrome) },
                    onLongPress = clips?.let { c -> { c.onSaveRegion(env.pages[current].index) } },
                )
            } else {
                PagedReader(
                    env = env,
                    spreads = spreads,
                    startSpread = startSpread,
                    rtl = rtl,
                    nav = nav,
                    reducedMotion = reducedMotion,
                    endCard = end,
                    onMoved = onMoved,
                    onTap = { action ->
                        when (action) {
                            TapAction.NEXT -> {
                                mark { "comic.turn page=${current + 1}" }
                                nav.next()
                            }
                            TapAction.PREVIOUS -> nav.previous()
                            TapAction.TOGGLE_CHROME -> onChromeChange(!chrome)
                        }
                    },
                    onLongPress = clips?.let { c -> { page: Int -> c.onSaveRegion(env.pages[page].index) } },
                )
            }
        }

        val returnPage = clips?.returnPage
        if (returnPage != null) {
            OutlinedButton(
                onClick = {
                    // The visit ends first, so that the move back is saved like any other.
                    clips.onReturn()
                    nav.goTo(returnPage - 1)
                },
                colors = ButtonDefaults.outlinedButtonColors(containerColor = palette.chrome),
                modifier =
                    Modifier
                        .align(Alignment.TopCenter)
                        .windowInsetsPadding(WindowInsets.statusBars)
                        .padding(top = 64.dp)
                        .testTag(TAG_RETURN),
            ) { Text(stringResource(R.string.comic_return_place), color = palette.onBackground) }
        }

        val enter = if (reducedMotion) EnterTransition.None else fadeIn()
        val exit = if (reducedMotion) ExitTransition.None else fadeOut()
        AnimatedVisibility(chrome, Modifier.align(Alignment.TopCenter), enter = enter, exit = exit) {
            TopBar(
                title,
                palette,
                onBack = onExit,
                onSettings = { onShowSettings(!showSettings) },
                actions = { clips?.let { ClipButton(it, env.pages[current].index) } },
                bookmark =
                    bookmarks?.let {
                        BookmarkButton(
                            marked = (current + 1) in it.pages,
                            onToggle = { it.onToggle(current + 1, count) },
                            onList = { onShowBookmarks(!showBookmarks) },
                        )
                    },
            )
        }
        AnimatedVisibility(chrome, Modifier.align(Alignment.BottomCenter), enter = enter, exit = exit) {
            Column {
                if (showSettings) {
                    SettingsPanel(
                        settings = settings,
                        palette = palette,
                        onChange = onSettingsChanged,
                        onClose = { onShowSettings(false) },
                        onUseForAll = onUseForAll?.let { use -> { use(settings) } },
                    )
                }
                if (showBookmarks && bookmarks != null) {
                    BookmarksPanel(
                        pages = bookmarks.pages,
                        palette = palette,
                        onGo = {
                            nav.goTo(it - 1)
                            onShowBookmarks(false)
                        },
                        onRemove = { bookmarks.onToggle(it, count) },
                        onClose = { onShowBookmarks(false) },
                    )
                }
                BottomBar(env, current, rtl, onGoTo = { nav.goTo(it) })
            }
        }
    }
}

/** What is on screen, for TalkBack: "Page 12 of 180", or "Pages 12 and 13 of 180" in a spread. */
@Composable
private fun shownDescription(spreads: List<List<Int>>, current: Int, count: Int, webtoon: Boolean): String {
    val spread = if (webtoon) listOf(current) else spreads.getOrNull(spreadIndexOf(spreads, current)) ?: listOf(current)
    return if (spread.size > 1) {
        stringResource(R.string.comic_pages_of, spread.first() + 1, spread.last() + 1, count)
    } else {
        stringResource(R.string.comic_page_of, spread.first() + 1, count)
    }
}

