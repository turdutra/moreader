package app.moreader.feature.comic

import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp

/**
 * One page: a frame of the right proportions (so the layout does not jump while the image loads)
 * with the image fitted into it. The frame, not the image, carries the "Page 12 of 180"
 * description, so TalkBack reads it while the page is still loading.
 */
@Composable
internal fun PageCell(
    env: ReaderEnv,
    page: Int,
    widthPx: Int,
    fit: PageFit,
    modifier: Modifier = Modifier,
    alignment: Alignment = Alignment.Center,
) {
    val info = env.pages[page]
    val density = LocalDensity.current
    val ratio = env.aspectOf(page)
    val description = stringResource(R.string.comic_page_of, page + 1, env.pages.size)
    val frame =
        when (fit) {
            PageFit.SCREEN -> modifier
            PageFit.WIDTH -> modifier.aspectRatio(ratio ?: DEFAULT_ASPECT)
            PageFit.HEIGHT ->
                if (ratio != null) {
                    modifier.fillMaxHeight().aspectRatio(ratio)
                } else {
                    modifier.fillMaxHeight().widthIn(min = 200.dp)
                }
            PageFit.ORIGINAL -> {
                val w = info.width ?: env.natural[page]?.width
                val h = info.height ?: env.natural[page]?.height
                if (w != null && h != null && w > 0 && h > 0) {
                    modifier.size(with(density) { w.toDp() }, with(density) { h.toDp() })
                } else {
                    modifier.size(240.dp)
                }
            }
        }
    Box(frame.semantics { contentDescription = description; role = Role.Image }) {
        PageImage(
            model = env.model(page, widthPx),
            widthPx = widthPx,
            page = info,
            imageLoader = env.imageLoader,
            palette = env.palette,
            contentScale = ContentScale.Fit,
            alignment = alignment,
            modifier = Modifier.fillMaxSize(),
            onLoaded = { w, h -> if (info.aspectRatio == null) env.natural[page] = IntSize(w, h) },
        )
    }
}

/**
 * The pages of one spread, in screen order, fitted as [PageFit] asks. WIDTH, HEIGHT and ORIGINAL
 * scroll when the page is larger than the window (the scrolling is off while zoomed: then the
 * zoom pans).
 */
@Composable
internal fun PageSurface(env: ReaderEnv, ordered: List<Int>, scrollEnabled: Boolean) {
    val across = ordered.size
    when (env.fit) {
        PageFit.SCREEN ->
            Row(Modifier.fillMaxSize()) {
                ordered.forEachIndexed { i, page ->
                    PageCell(
                        env,
                        page,
                        env.widthFor(page, across),
                        PageFit.SCREEN,
                        Modifier.weight(1f).fillMaxHeight(),
                        alignment = spreadAlignment(i, across),
                    )
                }
            }
        PageFit.WIDTH ->
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState(), enabled = scrollEnabled)) {
                    Row(Modifier.fillMaxWidth()) {
                        ordered.forEachIndexed { i, page ->
                            PageCell(
                                env,
                                page,
                                env.widthFor(page, across),
                                PageFit.WIDTH,
                                Modifier.weight(1f),
                                alignment = spreadAlignment(i, across),
                            )
                        }
                    }
                }
            }
        PageFit.HEIGHT ->
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                Row(Modifier.fillMaxHeight().horizontalScroll(rememberScrollState(), enabled = scrollEnabled)) {
                    ordered.forEach { page ->
                        PageCell(env, page, env.widthFor(page, across), PageFit.HEIGHT)
                    }
                }
            }
        PageFit.ORIGINAL ->
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                Column(Modifier.verticalScroll(rememberScrollState(), enabled = scrollEnabled)) {
                    Row(Modifier.horizontalScroll(rememberScrollState(), enabled = scrollEnabled)) {
                        ordered.forEach { page -> PageCell(env, page, 0, PageFit.ORIGINAL) }
                    }
                }
            }
    }
}

/** In a spread the left page hugs the right edge and the right page the left, so they meet. */
private fun spreadAlignment(position: Int, count: Int): Alignment =
    when {
        count < 2 -> Alignment.Center
        position == 0 -> Alignment.CenterEnd
        else -> Alignment.CenterStart
    }
