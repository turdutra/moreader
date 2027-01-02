package app.moreader.feature.comic

import androidx.compose.animation.core.LinearOutSlowInEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.gestures.animateScrollBy
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.platform.testTag
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.widthIn
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch

/** How a page slides in after a tap or a key. Compose's own spring takes 390 ms to come to rest, all of them waiting. */
private val TURN = tween<Float>(durationMillis = 200, easing = LinearOutSlowInEasing)

/**
 * Paged mode: one pager page per spread (and one for the end card). Right-to-left reverses the
 * pager, so swiping right goes forward, and [screenOrder] puts a spread's first page on the right.
 * Swiping is off while the current page is zoomed.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
internal fun PagedReader(
    env: ReaderEnv,
    spreads: List<List<Int>>,
    startSpread: Int,
    rtl: Boolean,
    nav: PageNav,
    reducedMotion: Boolean,
    endCard: EndCardData?,
    onMoved: (page: Int) -> Unit,
    onTap: (TapAction) -> Unit,
    onLongPress: ((page: Int) -> Unit)? = null,
) {
    val total = spreads.size + if (endCard != null) 1 else 0
    val pagerState = rememberPagerState(initialPage = startSpread.coerceIn(0, total - 1)) { total }
    val scope = rememberCoroutineScope()
    val zoomedPages = remember { mutableStateMapOf<Int, Boolean>() }
    val canSwipe by remember { derivedStateOf { zoomedPages.values.none { it } } }
    val latestMoved by rememberUpdatedState(onMoved)
    // The pages beside the one on screen are made with it; their images wait for its own.
    val around by remember(env, spreads) {
        derivedStateOf { spreads.getOrNull(pagerState.settledPage)?.let(env.order::here) ?: true }
    }

    fun scrollTo(target: Int) {
        scope.launch {
            if (reducedMotion) pagerState.scrollToPage(target) else pagerState.animateScrollToPage(target, animationSpec = TURN)
        }
    }
    SideEffect {
        nav.next = { (pagerState.currentPage + 1).takeIf { it < total }?.let(::scrollTo) }
        nav.previous = { (pagerState.currentPage - 1).takeIf { it >= 0 }?.let(::scrollTo) }
        nav.goTo = { page -> scrollTo(spreadIndexOf(spreads, page)) }
    }
    // The first value is where the reader opened: only moves after it are the reader's own.
    LaunchedEffect(pagerState, spreads) {
        snapshotFlow { pagerState.settledPage }.drop(1).collect { settled ->
            spreads.getOrNull(settled)?.let { latestMoved(it.last()) }
        }
    }

    HorizontalPager(
        state = pagerState,
        modifier = Modifier.fillMaxSize().testTag(TAG_PAGER),
        reverseLayout = rtl,
        userScrollEnabled = canSwipe,
        beyondViewportPageCount = 1,
        // By page and half: a page that turns out to be wide, and so becomes two, does not move the one on screen.
        key = { index -> spreads.getOrNull(index)?.let { it.first() * 2 + (halfOf(spreads, index) ?: 0) } ?: -1 },
    ) { index ->
        val spread = spreads.getOrNull(index)
        if (spread != null) {
            SpreadPage(
                env = env,
                spread = spread,
                half = halfOf(spreads, index),
                rtl = rtl,
                isCurrent = pagerState.settledPage == index,
                mayLoad = around || index == pagerState.settledPage || index == pagerState.targetPage,
                onZoomed = { zoomedPages[index] = it },
                onTap = onTap,
                onLongPress = onLongPress,
            )
        } else if (endCard != null) {
            EndCardPage(endCard.label, endCard.onNext, env.palette)
        }
    }
}

@Composable
private fun SpreadPage(
    env: ReaderEnv,
    spread: List<Int>,
    half: Int?,
    rtl: Boolean,
    isCurrent: Boolean,
    mayLoad: Boolean,
    onZoomed: (Boolean) -> Unit,
    onTap: (TapAction) -> Unit,
    onLongPress: ((page: Int) -> Unit)?,
) {
    val zoom = remember { ZoomState() }
    val latestZoomed by rememberUpdatedState(onZoomed)
    LaunchedEffect(zoom.zoomed) { latestZoomed(zoom.zoomed) }
    DisposableEffect(Unit) { onDispose { latestZoomed(false) } }
    LaunchedEffect(isCurrent) { if (!isCurrent) zoom.reset() }

    Box(
        Modifier
            .fillMaxSize()
            .clipToBounds()
            .testTag(TAG_PAGE)
            .zoomGestures(
                zoom,
                singleFingerPan = true,
                onLongPress =
                    onLongPress?.let { press ->
                        { x, width ->
                            val ordered = screenOrder(spread, rtl)
                            press(ordered[((x / width) * ordered.size).toInt().coerceIn(0, ordered.size - 1)])
                        }
                    },
            ) { x, width -> onTap(tapAction(x, width, rtl)) },
    ) {
        Box(Modifier.fillMaxSize().zoomLayer(zoom)) {
            PageSurface(env, screenOrder(spread, rtl), scrollEnabled = !zoom.zoomed, mayLoad = mayLoad, half = half)
        }
    }
}

/**
 * Webtoon mode: one continuous vertical strip. The current page is the one under the reading
 * line; it is only reported once the reader has scrolled or moved (opening must not rewrite the
 * saved position). Pinch zooms the strip; a one-finger drag always scrolls.
 */
@Composable
internal fun WebtoonReader(
    env: ReaderEnv,
    startPage: Int,
    nav: PageNav,
    reducedMotion: Boolean,
    endCard: EndCardData?,
    onMoved: (page: Int) -> Unit,
    onTap: () -> Unit,
    onLongPress: (() -> Unit)? = null,
) {
    val count = env.pages.size
    val listState = rememberLazyListState(initialFirstVisibleItemIndex = startPage.coerceIn(0, count - 1))
    val scope = rememberCoroutineScope()
    val zoom = remember { ZoomState() }
    var interacted by remember { mutableStateOf(false) }
    val latestMoved by rememberUpdatedState(onMoved)
    val widthPx = env.webtoonWidth()

    SideEffect {
        nav.next = { scrollScreen(scope, listState, 0.9f, reducedMotion) { interacted = true } }
        nav.previous = { scrollScreen(scope, listState, -0.9f, reducedMotion) { interacted = true } }
        nav.goTo = { page ->
            interacted = true
            latestMoved(page)
            scope.launch {
                if (reducedMotion) listState.scrollToItem(page) else listState.animateScrollToItem(page)
            }
        }
    }
    LaunchedEffect(listState) {
        snapshotFlow { listState.isScrollInProgress }.first { it }
        interacted = true
    }
    LaunchedEffect(listState, count) {
        snapshotFlow {
            if (!interacted) {
                null
            } else {
                val info = listState.layoutInfo
                webtoonVisiblePage(
                    info.visibleItemsInfo.map { VisibleItem(it.index, it.offset, it.size) },
                    info.viewportSize.height,
                    count,
                )
            }
        }.filterNotNull().collect { latestMoved(it) }
    }

    Box(
        Modifier
            .fillMaxSize()
            .clipToBounds()
            .zoomGestures(zoom, singleFingerPan = false, onLongPress = onLongPress?.let { press -> { _, _ -> press() } }) { _, _ ->
                onTap()
            },
    ) {
        LazyColumn(
            state = listState,
            modifier = Modifier.fillMaxSize().zoomLayer(zoom).testTag(TAG_WEBTOON),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            items(count, key = { it }) { page ->
                PageCell(
                    env,
                    page,
                    widthPx,
                    PageFit.WIDTH,
                    Modifier.widthIn(max = WEBTOON_MAX_WIDTH_DP.dp).fillMaxWidth(),
                )
            }
            if (endCard != null) {
                item(key = "end") {
                    EndCard(endCard.label, endCard.onNext, env.palette, Modifier.fillMaxWidth())
                }
            }
        }
    }
}

private fun scrollScreen(
    scope: kotlinx.coroutines.CoroutineScope,
    state: androidx.compose.foundation.lazy.LazyListState,
    screens: Float,
    reducedMotion: Boolean,
    onStart: () -> Unit,
) {
    onStart()
    scope.launch {
        val by = state.layoutInfo.viewportSize.height * screens
        if (reducedMotion) state.scrollBy(by) else state.animateScrollBy(by)
    }
}
