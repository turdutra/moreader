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
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.ColorMatrix
import androidx.compose.ui.graphics.Paint
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.layout.ScaleFactor
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import kotlin.math.roundToInt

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
    mayLoad: Boolean = true,
    /** 0 or 1 when the page is read in halves. */
    half: Int? = null,
) {
    val info = env.pages[page]
    val density = LocalDensity.current
    val view = env.viewOf(page, half)
    // The shape of what is shown, not of the whole page.
    val ratio = env.aspectOf(page)?.let { it * view.w / view.h }
    // The numbers of the pages, as the bar says them: hidden ones are counted.
    val description = stringResource(R.string.comic_page_of, info.index + 1, env.pages.last().index + 1)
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
                    // More pixels than Compose can lay out: as large as it can be.
                    val scale = minOf(1f, MAX_SIDE_PX / maxOf(w, h))
                    modifier.size(with(density) { (w * view.w * scale).toDp() }, with(density) { (h * view.h * scale).toDp() })
                } else {
                    modifier.size(240.dp)
                }
            }
        }
    val outline =
        env.outline
            ?.takeIf { it.page == info.index }
            ?.let { toShown(PageBox(it.x, it.y, it.width, it.height), view) }
    val outlined =
        if (outline == null) {
            Modifier
        } else {
            Modifier.drawWithContent {
                drawContent()
                val at = fitted(size, ratio, alignment)
                drawRect(
                    color = OUTLINE_COLOR,
                    topLeft = Offset(at.left + outline.x * at.width, at.top + outline.y * at.height),
                    size = Size(outline.w * at.width, outline.h * at.height),
                    style = Stroke(width = 3.dp.toPx()),
                )
            }
        }
    // What is beside the shown part must not show in the room the page leaves free.
    val clipped =
        if (view.isWhole) {
            Modifier
        } else {
            Modifier.drawWithContent {
                val at = fitted(size, ratio, alignment)
                clipRect(at.left, at.top, at.right, at.bottom) { this@drawWithContent.drawContent() }
            }
        }
    val context = LocalContext.current
    var arrived by remember(page, widthPx) { mutableStateOf(false) }
    // Beside the one on screen it is looked at before anybody turns to it.
    LaunchedEffect(env, page, arrived) { if (arrived) env.look(context, page, widthPx) }
    Box(
        frame
            .semantics { contentDescription = description; role = Role.Image }
            .then(outlined)
            .toned(env.tone),
    ) {
        PageImage(
            model = env.model(page, widthPx),
            widthPx = widthPx,
            page = info,
            imageLoader = env.imageLoader,
            palette = env.palette,
            contentScale = if (view.isWhole) ContentScale.Fit else ViewScale(view),
            alignment = if (view.isWhole) alignment else ViewAlignment(view, alignment),
            modifier = Modifier.fillMaxSize().then(clipped),
            onLoaded = { w, h -> if (info.aspectRatio == null) env.natural[page] = IntSize(w, h) },
            onArrived = { shown ->
                env.order.arrived(page)
                if (shown) {
                    arrived = true
                    env.onPageShown()
                }
            },
            mayLoad = mayLoad,
            tallLimit = env.tallLimit,
        )
    }
}

/** Where a picture of [shape] (width over height) sits in a frame of [size]: fitted, and aligned. */
private fun fitted(size: Size, shape: Float?, alignment: Alignment): Rect {
    val ratio = shape ?: (size.width / size.height)
    val width = minOf(size.width, size.height * ratio)
    val height = width / ratio
    val at =
        alignment.align(
            IntSize(width.toInt(), height.toInt()),
            IntSize(size.width.toInt(), size.height.toInt()),
            LayoutDirection.Ltr,
        )
    return Rect(Offset(at.x.toFloat(), at.y.toFloat()), Size(width, height))
}

/** Scales the whole image so that its part [view] fits the frame. */
internal data class ViewScale(val view: PageBox) : ContentScale {
    override fun computeScaleFactor(srcSize: Size, dstSize: Size): ScaleFactor {
        val scale = minOf(dstSize.width / (srcSize.width * view.w), dstSize.height / (srcSize.height * view.h))
        return ScaleFactor(scale, scale)
    }
}

/** Places the whole image, already scaled, so that its part [view] sits where [base] would put it. */
internal data class ViewAlignment(val view: PageBox, val base: Alignment) : Alignment {
    override fun align(size: IntSize, space: IntSize, layoutDirection: LayoutDirection): IntOffset {
        val part = IntSize((size.width * view.w).roundToInt(), (size.height * view.h).roundToInt())
        val at = base.align(part, space, layoutDirection)
        return IntOffset(at.x - (size.width * view.x).roundToInt(), at.y - (size.height * view.y).roundToInt())
    }
}

/** Draws through the colour matrix [tone]: a filter on drawing, the decoded page stays as it is. */
internal fun Modifier.toned(tone: FloatArray?): Modifier =
    if (tone == null) {
        this
    } else {
        drawWithCache {
            val paint = Paint().apply { colorFilter = ColorFilter.colorMatrix(ColorMatrix(tone.copyOf())) }
            onDrawWithContent {
                drawIntoCanvas { canvas ->
                    canvas.saveLayer(Rect(Offset.Zero, size), paint)
                    drawContent()
                    canvas.restore()
                }
            }
        }
    }

private val OUTLINE_COLOR = Color(0xFFFF8A00)

/** Both sides of a page at its original size fit Compose's constraints up to here. */
private const val MAX_SIDE_PX = 32_000f

/**
 * The pages of one spread, in screen order, fitted as [PageFit] asks. WIDTH, HEIGHT and ORIGINAL
 * scroll when the page is larger than the window (the scrolling is off while zoomed: then the
 * zoom pans).
 */
@Composable
internal fun PageSurface(
    env: ReaderEnv,
    ordered: List<Int>,
    scrollEnabled: Boolean,
    mayLoad: Boolean = true,
    /** 0 or 1 when the one page is read in halves. */
    half: Int? = null,
) {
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
                        mayLoad = mayLoad,
                        half = half,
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
                                mayLoad = mayLoad,
                                half = half,
                            )
                        }
                    }
                }
            }
        PageFit.HEIGHT ->
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                Row(Modifier.fillMaxHeight().horizontalScroll(rememberScrollState(), enabled = scrollEnabled)) {
                    ordered.forEach { page ->
                        PageCell(env, page, env.widthFor(page, across), PageFit.HEIGHT, mayLoad = mayLoad, half = half)
                    }
                }
            }
        PageFit.ORIGINAL ->
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                Column(Modifier.verticalScroll(rememberScrollState(), enabled = scrollEnabled)) {
                    Row(Modifier.horizontalScroll(rememberScrollState(), enabled = scrollEnabled)) {
                        ordered.forEach { page -> PageCell(env, page, 0, PageFit.ORIGINAL, mayLoad = mayLoad, half = half) }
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
