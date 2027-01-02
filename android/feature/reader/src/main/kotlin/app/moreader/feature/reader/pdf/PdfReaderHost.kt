package app.moreader.feature.reader.pdf

import android.annotation.SuppressLint
import android.content.Context
import android.net.Uri
import android.os.Build
import android.util.SparseArray
import android.view.ContextThemeWrapper
import android.view.GestureDetector
import android.view.MotionEvent
import android.view.ViewConfiguration
import android.widget.FrameLayout
import androidx.annotation.RequiresApi
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.util.size
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.pdf.Highlight
import androidx.pdf.PdfDocument
import androidx.pdf.PdfPasswordException
import androidx.pdf.PdfPoint
import androidx.pdf.PdfRect
import androidx.pdf.SandboxedPdfLoader
import androidx.pdf.content.ExternalLink
import androidx.pdf.event.PdfTrackingEvent
import androidx.pdf.event.RequestFailureEvent
import androidx.pdf.selection.ContextMenuComponent
import androidx.pdf.selection.Selection
import androidx.pdf.selection.model.TextSelection
import androidx.pdf.view.PdfView
import app.moreader.feature.reader.BookFormat
import app.moreader.feature.reader.R
import app.moreader.feature.reader.ReaderSession
import app.moreader.feature.reader.locator.BookPosition
import app.moreader.feature.reader.marks.SearchState
import app.moreader.feature.reader.readium.ReadiumBook
import app.moreader.marks.markDrawn
import app.moreader.marks.timed
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import org.readium.r2.shared.util.Try
import java.io.File
import java.io.IOException
import kotlin.math.abs

/** Longer than this without a document: something hangs, and the simple view takes over. */
private const val OPEN_TIMEOUT_MS = 30_000L

/** Why the new view was given up: [cause]. */
internal class PdfViewFailed(
    cause: Throwable,
) : Exception("The PDF view failed; the simple view took over", cause)

/** A file that is locked or broken is the file's doing, which the simple view says; the view is not to blame. */
internal fun blamesView(error: Throwable): Boolean = error !is PdfPasswordException && error !is IOException

/**
 * Hosts `androidx.pdf`'s `PdfView` (ADR 0039, 9): it draws the pages from a document that an isolated process parses, and
 * everything else is [PdfReaderController]'s. Only composed where [PdfSupport] says the phone can.
 */
@RequiresApi(Build.VERSION_CODES.R)
@SuppressLint("RestrictedApi", "NewApi")
@Composable
internal fun PdfReaderHost(
    file: File,
    start: BookPosition?,
    session: ReaderSession,
    background: Int,
    guard: PdfGuard,
    onPosition: (BookPosition) -> Unit,
    onFailed: (Throwable) -> Unit,
    modifier: Modifier = Modifier,
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val latestPosition by rememberUpdatedState(onPosition)
    val latestFailed by rememberUpdatedState(onFailed)
    val pageName = LocalResources.current.getString(R.string.reader_page_label)
    var document by remember(file) { mutableStateOf<PdfDocument?>(null) }
    var controller by remember { mutableStateOf<PdfReaderController?>(null) }
    val screen = remember { ViewScreen() }

    // The marker that tells a crash with this book on screen (see PdfGuard).
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    DisposableEffect(file, lifecycle) {
        val observer =
            LifecycleEventObserver { _, event ->
                when (event) {
                    Lifecycle.Event.ON_START -> guard.opening(file)
                    Lifecycle.Event.ON_STOP -> guard.left(file)
                    else -> Unit
                }
            }
        lifecycle.addObserver(observer)
        onDispose {
            lifecycle.removeObserver(observer)
            guard.left(file)
        }
    }

    LaunchedEffect(file) {
        session.loading = true
        try {
            guard.opening(file)
            document =
                timed({ "pdf.open" }) {
                    withTimeout(OPEN_TIMEOUT_MS) { SandboxedPdfLoader(context.applicationContext).openDocument(Uri.fromFile(file)) }
                }
            if (document?.pageCount == 0) throw IOException("The PDF has no pages")
        } catch (e: kotlinx.coroutines.TimeoutCancellationException) {
            latestFailed(e)
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            latestFailed(e)
        } catch (e: OutOfMemoryError) {
            latestFailed(e)
        }
    }
    DisposableEffect(document) {
        val open = document
        onDispose { open?.let { runCatching { it.close() } } }
    }
    DisposableEffect(Unit) {
        onDispose {
            session.commands = null
            session.selection = null
            session.speech = null
            session.search = SearchState()
            session.searchable = false
        }
    }

    AndroidView(
        factory = { ctx -> PdfFrame(ctx).also { screen.frame = it } },
        update = { it.view.setBackgroundColor(background) },
        modifier = modifier.fillMaxSize(),
    )

    val opened = document
    LaunchedEffect(opened) {
        if (opened == null || opened.pageCount == 0) return@LaunchedEffect
        val frame = screen.frame ?: return@LaunchedEffect
        val made =
            PdfReaderController(
                screen,
                SandboxedPages(opened),
                session,
                scope,
                start,
                { latestPosition(it) },
                { pageName.format(it + 1) },
                { latestFailed(it) },
            )
        screen.controller = made
        frame.listen(made, session) { latestFailed(it) }
        controller = made
        frame.view.pdfDocument = opened
        session.commands = made
        session.searchable = true
        session.speech = {
            createPdfSpeech(
                context.applicationContext,
                file,
                pageOf(session.position, opened.pageCount) ?: 0,
                session.title,
                session.language,
            )
        }
    }

    // The contents, the title and the language come from Readium, which reads them: `androidx.pdf` has no outline.
    LaunchedEffect(file, controller) {
        val current = controller ?: return@LaunchedEffect
        val opening = timed({ "pdf.contents" }) { ReadiumBook.open(context, file, BookFormat.Pdf) }
        val book = (opening as? Try.Success)?.value ?: return@LaunchedEffect
        try {
            session.title = book.title ?: session.title
            session.language =
                book.publication.metadata.languages
                    .firstOrNull()
            withContext(Dispatchers.Main) { current.contents(book.toc) }
        } finally {
            book.close()
        }
    }
}

/** The `PdfView` and, around it, the taps it keeps to itself. */
@SuppressLint("ViewConstructor", "NewApi")
internal class PdfFrame(
    context: Context,
) : FrameLayout(context) {
    val view = PdfView(ContextThemeWrapper(context, R.style.Theme_Moreader_PdfView))
    var onTap: (Float, Float) -> Unit = { _, _ -> }
    var onMove: () -> Unit = {}

    private val slop = ViewConfiguration.get(context).scaledTouchSlop
    private var downX = 0f
    private var downY = 0f
    private val taps =
        GestureDetector(
            context,
            object : GestureDetector.SimpleOnGestureListener() {
                override fun onSingleTapConfirmed(e: MotionEvent): Boolean {
                    onTap(e.x, e.y)
                    return true
                }
            },
        )

    init {
        addView(view, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT))
    }

    override fun dispatchTouchEvent(event: MotionEvent): Boolean {
        // Fed first, so that its message of a confirmed tap comes before the view's own.
        taps.onTouchEvent(event)
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                downX = event.x
                downY = event.y
            }

            MotionEvent.ACTION_MOVE -> {
                if (event.pointerCount > 1 || abs(event.x - downX) > slop || abs(event.y - downY) > slop) onMove()
            }
        }
        return super.dispatchTouchEvent(event)
    }

    @SuppressLint("RestrictedApi")
    fun listen(
        controller: PdfReaderController,
        session: ReaderSession,
        onDied: (Throwable) -> Unit,
    ) {
        onMove = controller::moved
        onTap = { x, y ->
            val point = view.viewToPdfPoint(x, y)?.let { PagePoint(it.pageNum, it.x, it.y) }
            controller.tapped(x, view.width.toFloat(), point)
        }
        view.addOnViewportChangedListener(
            object : PdfView.OnViewportChangedListener {
                override fun onViewportChanged(
                    firstVisiblePage: Int,
                    visiblePagesCount: Int,
                    pageLocations: SparseArray<android.graphics.RectF>,
                    zoomLevel: Float,
                ) {
                    val shown =
                        (0 until pageLocations.size).map {
                            val area = pageLocations.valueAt(it)
                            ShownPage(pageLocations.keyAt(it), area.top, area.bottom)
                        }
                    controller.viewport(shown, view.height)
                }
            },
        )
        view.addOnFirstContentLoadListener {
            markDrawn { "book.drawn" }
            controller.loaded()
        }
        // Our own panel instead of the library's menu (ADR 0020).
        view.addSelectionMenuItemPreparer(
            object : PdfView.SelectionMenuItemPreparer {
                override fun onPrepareSelectionMenuItems(components: MutableList<ContextMenuComponent>) = components.clear()
            },
        )
        view.addOnSelectionChangedListener(
            object : PdfView.OnSelectionChangedListener {
                override fun onSelectionChanged(newSelection: Selection?) {
                    val selection = newSelection as? TextSelection
                    val first = selection?.bounds?.firstOrNull()
                    if (selection == null || first == null) {
                        controller.unselected()
                        return
                    }
                    val top = view.pdfToViewPoint(PdfPoint(first.pageNum, first.left, first.top))?.y ?: 0f
                    controller.selected(
                        first.pageNum,
                        selection.text.toString(),
                        PageBox(first.left, first.top, first.right, first.bottom),
                        lowerHalf = top > view.height / 2,
                    )
                }
            },
        )
        view.setLinkClickListener(
            object : PdfView.LinkClickListener {
                override fun onLinkClicked(externalLink: ExternalLink): Boolean {
                    session.externalUrl = externalLink.uri.toString()
                    return true
                }
            },
        )
        view.requestFailedListener =
            object : PdfView.EventListener {
                override fun onEvent(event: PdfTrackingEvent) {
                    if (event is RequestFailureEvent) onDied(event.exception)
                }
            }
    }
}

/** [PdfScreen] over the `PdfView`. */
@SuppressLint("NewApi")
private class ViewScreen : PdfScreen {
    var frame: PdfFrame? = null
    var controller: PdfReaderController? = null

    private val view: PdfView? get() = frame?.view?.takeIf { it.pdfDocument != null }

    override fun scrollToPage(page: Int) {
        view?.scrollToPage(page)
    }

    override fun scrollTo(
        page: Int,
        box: PageBox,
    ) {
        view?.scrollToPosition(PdfPoint(page, box.left, box.top))
    }

    override fun paint(areas: List<Painted>) {
        view?.setHighlights(
            areas.map { Highlight(PdfRect(it.page, it.box.left, it.box.top, it.box.right, it.box.bottom), it.color) },
        )
    }

    override fun clearSelection() {
        view?.clearCurrentSelection()
    }
}
