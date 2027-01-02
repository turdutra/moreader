@file:OptIn(ExperimentalReadiumApi::class, DelicateReadiumApi::class)

package app.moreader.feature.reader.readium

import android.annotation.SuppressLint
import android.content.Context
import android.content.ContextWrapper
import android.view.View
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.text.HtmlCompat
import androidx.core.view.doOnAttach
import androidx.fragment.app.Fragment
import androidx.fragment.app.FragmentActivity
import androidx.fragment.app.FragmentContainerView
import androidx.fragment.app.FragmentManager
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.lifecycleScope
import app.moreader.feature.reader.BookFormat
import app.moreader.feature.reader.BookNote
import app.moreader.feature.reader.PageAction
import app.moreader.feature.reader.R
import app.moreader.feature.reader.ReaderCommands
import app.moreader.feature.reader.ReaderError
import app.moreader.feature.reader.ReaderSession
import app.moreader.feature.reader.Screen
import app.moreader.feature.reader.locator.BookPosition
import app.moreader.feature.reader.picture.TappedPicture
import app.moreader.feature.reader.picture.isWorthEnlarging
import app.moreader.feature.reader.picture.tapOpensPicture
import app.moreader.feature.reader.prefs.ReaderPrefs
import app.moreader.feature.reader.prefs.ReadingFlow
import app.moreader.feature.reader.tapAction
import app.moreader.feature.reader.web.TocEntry
import app.moreader.feature.reader.web.guardWebViews
import app.moreader.marks.mark
import app.moreader.marks.markDrawn
import app.moreader.marks.timed
import app.moreader.marks.whenMarked
import com.github.barteksc.pdfviewer.PDFView
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.launch
import org.readium.adapter.pdfium.navigator.PdfiumEngineProvider
import org.readium.r2.navigator.HyperlinkNavigator
import org.readium.r2.navigator.OverflowableNavigator
import org.readium.r2.navigator.epub.EpubNavigatorFactory
import org.readium.r2.navigator.epub.EpubNavigatorFragment
import org.readium.r2.navigator.input.InputListener
import org.readium.r2.navigator.input.TapEvent
import org.readium.r2.navigator.input.TargetElement
import org.readium.r2.navigator.pdf.PdfNavigatorFactory
import org.readium.r2.navigator.preferences.Configurable
import org.readium.r2.navigator.preferences.FontFamily
import org.readium.r2.navigator.preferences.ReadingProgression
import org.readium.r2.shared.DelicateReadiumApi
import org.readium.r2.shared.ExperimentalReadiumApi
import org.readium.r2.shared.publication.Link
import org.readium.r2.shared.publication.Locator
import org.readium.r2.shared.publication.indexOfFirstWithHref
import org.readium.r2.shared.publication.services.content.Content
import org.readium.r2.shared.publication.services.locateProgression
import org.readium.r2.shared.publication.services.positionsByReadingOrder
import org.readium.r2.shared.util.AbsoluteUrl
import org.readium.r2.shared.util.Url
import kotlin.math.roundToInt

internal tailrec fun Context.findFragmentActivity(): FragmentActivity? =
    when (this) {
        is FragmentActivity -> this
        is ContextWrapper -> baseContext.findFragmentActivity()
        else -> null
    }

private const val FRAGMENT_TAG = "moreader.readium.navigator"

private const val TURN_SETTLES_MS = 100L

/**
 * Hosts Readium's EPUB or PDF navigator fragment in Compose. The fragment is created from Readium's
 * own factory and added by hand (not through the activity's fragment factory), so a rotation or
 * process death never needs to recreate it behind our back: [SafeFragmentFactory] turns that case
 * into an empty fragment, and the composition adds a fresh navigator at the last position.
 */
@Composable
internal fun ReadiumReaderHost(
    book: ReadiumBook,
    start: BookPosition?,
    prefs: ReaderPrefs,
    session: ReaderSession,
    onPosition: (BookPosition) -> Unit,
    modifier: Modifier = Modifier,
    /** A chapter is on its page: the one that is read, or one beside it. */
    onPageLoaded: () -> Unit = {},
    /** A picture of the book was tapped (EPUB). */
    onPicture: (TappedPicture) -> Unit = {},
) {
    val context = LocalContext.current
    val activity = remember(context) { context.findFragmentActivity() }
    if (activity == null) {
        session.error = ReaderError.Resource(R.string.reader_error_activity)
        return
    }
    val systemDark = isSystemInDarkTheme()
    val latestPrefs by rememberUpdatedState(prefs)
    val latestDark by rememberUpdatedState(systemDark)
    val latestOnPosition by rememberUpdatedState(onPosition)
    val latestPageLoaded by rememberUpdatedState(onPageLoaded)
    val latestPicture by rememberUpdatedState(onPicture)
    val scope = rememberCoroutineScope()
    val containerId = remember { View.generateViewId() }
    val build = remember { session.build }
    var container by remember { mutableStateOf<FragmentContainerView?>(null) }
    var mounted by remember { mutableStateOf<Mount?>(null) }

    // Where to open: mapped once for this book; later positions go through `commands.goTo`.
    val initial by produceState<Initial?>(null, book) {
        value = Initial(start?.toReadiumLocator(book.publication, book.format))
    }

    AndroidView(
        factory = { ctx -> FragmentContainerView(ctx).apply { id = containerId }.also { container = it } },
        modifier = modifier.fillMaxSize(),
    )

    val view = container
    val ready = initial
    if (view != null && ready != null) {
        DisposableEffect(book, view) {
            val m =
                try {
                    timed({ "book.mount" }) {
                        when (book.format) {
                            BookFormat.Pdf -> {
                                pdfMount(book, ready.locator, latestPrefs, session)
                            }

                            else -> {
                                epubMount(
                                    book,
                                    ready.locator,
                                    latestPrefs,
                                    latestDark,
                                    session,
                                    onPicture = { latestPicture(it) },
                                ) { latestPageLoaded() }
                            }
                        }
                    }
                } catch (e: IllegalArgumentException) {
                    // Readium refuses a publication its navigator cannot show (a "PDF" with several parts,
                    // a restricted one): say so instead of crashing.
                    session.loading = false
                    session.error =
                        ReaderError.Resource(R.string.reader_error_show, listOf(e.message.orEmpty().substringAfter("] ")))
                    return@DisposableEffect onDispose {}
                }
            val fm: FragmentManager = activity.supportFragmentManager
            val attached =
                object : FragmentManager.FragmentLifecycleCallbacks() {
                    override fun onFragmentViewCreated(
                        fm: FragmentManager,
                        f: Fragment,
                        v: View,
                        savedInstanceState: android.os.Bundle?,
                    ) {
                        // The chapters are fragments inside the navigator, each with web views of its own.
                        guardWebViews(v) { session.rendererGone(build) }
                        if (f !== m.fragment) return
                        mark { "book.view" }
                        m.onViewCreated(
                            f,
                            scope,
                            { latestPrefs },
                            { latestDark },
                            { latestOnPosition(it) },
                        )
                    }
                }
            fm.registerFragmentLifecycleCallbacks(attached, true)
            mounted = m
            val add = {
                if (!fm.isStateSaved) {
                    val transaction = fm.beginTransaction()
                    // Empty fragments the fragment manager restored after a rotation (see SafeFragmentFactory).
                    fm.fragments.filter { it.tag == FRAGMENT_TAG && it !== m.fragment }.forEach { transaction.remove(it) }
                    transaction.replace(containerId, m.fragment, FRAGMENT_TAG).commitAllowingStateLoss()
                }
            }
            if (view.isAttachedToWindow) add() else view.doOnAttach { add() }
            onDispose {
                fm.unregisterFragmentLifecycleCallbacks(attached)
                session.commands = null
                // Queued behind the add, if that has not run yet: the fragment never outlives the screen.
                if (!fm.isDestroyed) fm.beginTransaction().remove(m.fragment).commitAllowingStateLoss()
                mounted = null
            }
        }
        // Settings changed: tell the navigator, which lays the page out anew ([KeepPlace] holds the words on it).
        LaunchedEffect(prefs, systemDark, mounted) { mounted?.submit(prefs, systemDark) }
    }
}

private class Initial(
    val locator: Locator?,
)

/** One navigator fragment and what it takes to wire it to the chrome. */
private abstract class Mount(
    val fragment: Fragment,
) {
    abstract fun onViewCreated(
        fragment: Fragment,
        scope: CoroutineScope,
        prefs: () -> ReaderPrefs,
        systemDark: () -> Boolean,
        onPosition: (BookPosition) -> Unit,
    )

    abstract fun submit(
        prefs: ReaderPrefs,
        systemDark: Boolean,
    )
}

@SuppressLint("RestrictedApi")
private fun epubMount(
    book: ReadiumBook,
    locator: Locator?,
    prefs: ReaderPrefs,
    systemDark: Boolean,
    session: ReaderSession,
    onPicture: (TappedPicture) -> Unit,
    onPageLoaded: () -> Unit,
): Mount {
    val factory = EpubNavigatorFactory(book.publication)
    var go: (Link) -> Unit = {}
    var loaded: () -> Unit = {}
    val listener =
        object : EpubNavigatorFragment.Listener {
            override fun onExternalLinkActivated(url: AbsoluteUrl) {
                session.externalUrl = url.toString()
            }

            override fun shouldFollowInternalLink(
                link: Link,
                context: HyperlinkNavigator.LinkContext?,
            ): Boolean {
                val text = (context as? HyperlinkNavigator.FootnoteContext)?.let { noteText(it.noteContent) }
                val note =
                    text?.let {
                        BookNote(it) {
                            session.jump()
                            go(link)
                        }
                    }
                session.followed(note)
                return note == null
            }
        }
    val selection = ReadiumSelection(session)
    val fragmentFactory =
        factory.createFragmentFactory(
            initialLocator = locator,
            initialPreferences = prefs.toEpubPreferences(systemDark, book.ownFonts),
            listener = listener,
            paginationListener =
                object : EpubNavigatorFragment.PaginationListener {
                    override fun onPageLoaded() {
                        markDrawn { "book.drawn" }
                        loaded()
                        onPageLoaded()
                    }
                },
            // Our own panel instead of Android's copy/share toolbar.
            configuration =
                EpubNavigatorFragment.Configuration {
                    selectionActionModeCallback = selection
                    for (font in book.ownFonts) {
                        val url = Url("https://readium_package/$FONT_FOLDER${font.path}") ?: continue
                        addFontFamilyDeclaration(FontFamily(font.family)) { addFontFace { addSource(url) } }
                    }
                },
        )
    val fragment = fragmentFactory.instantiate(EpubNavigatorFragment::class.java.classLoader!!, EpubNavigatorFragment::class.java.name)
    val navigator = fragment as EpubNavigatorFragment
    go = { navigator.go(it, animated = false) }

    /** Runs [script] in the chapter on screen: at once, so that it is there before what comes right behind it. */
    fun run(script: String) {
        if (fragment.view == null) return
        fragment.viewLifecycleOwner.lifecycleScope.launch(start = CoroutineStart.UNDISPATCHED) { navigator.evaluateJavascript(script) }
    }
    loaded = { run(KeepPlace.SCRIPT) }
    return object : Mount(fragment) {
        override fun onViewCreated(
            fragment: Fragment,
            scope: CoroutineScope,
            prefs: () -> ReaderPrefs,
            systemDark: () -> Boolean,
            onPosition: (BookPosition) -> Unit,
        ) {
            val picture = { target: TargetElement, action: PageAction ->
                val density = fragment.resources.displayMetrics.density
                val worth =
                    isWorthEnlarging(target.rect.width() / density, target.rect.height() / density) &&
                        tapOpensPicture(action, target.rect.width(), navigator.publicationView.width.toFloat())
                val element = target.content
                val isPicture = element is Content.ImageElement || element is Content.SvgElement
                if (worth && isPicture) {
                    scope.launch { epubPicture(book.publication, element)?.let(onPicture) }
                }
                worth && isPicture
            }
            wire(navigator, navigator, book, session, scope, fragment, onPosition, picture) {
                run(QuickTurns.SCRIPT)
                run(KeepPlace.SCRIPT)
            }
            val epub = EpubExtras(navigator, book, session, fragment.viewLifecycleOwner.lifecycleScope)
            selection.attach(navigator, fragment.viewLifecycleOwner.lifecycleScope)
            session.commands = epub.commands(checkNotNull(session.commands))
            navigator.addDecorationListener(EpubExtras.MARKS, epub)
            fragment.viewLifecycleOwner.lifecycleScope.launch {
                snapshotFlow { session.asks }.collectLatest {
                    // Which chapter is the one on screen is settled a moment after the turn. A script runs once it is there.
                    delay(TURN_SETTLES_MS)
                    navigator.evaluateJavascript("0")
                    session.pageAsked = false
                }
            }
            session.language = book.publication.metadata.languages
                .firstOrNull()
            fragment.viewLifecycleOwner.lifecycleScope.launch {
                timeScreens(navigator, book, session) { prefs().flow == ReadingFlow.Scrolled }
            }
            fragment.viewLifecycleOwner.lifecycleScope.launch { session.placeOf = placesOf(book) }
            submit(prefs(), systemDark())
        }

        override fun submit(
            prefs: ReaderPrefs,
            systemDark: Boolean,
        ) {
            if (!fragment.isAdded) return
            run(KeepPlace.SCRIPT)
            navigator.submitPreferences(prefs.toEpubPreferences(systemDark, book.ownFonts))
        }
    }
}

/**
 * The words of a note Readium found behind a link that the book marks as a reference (HTML, cleaned by Readium), one
 * line per paragraph. Null when there is nothing to read: the link pointed at the number of the note only, or at a
 * whole chapter. Then the link is followed.
 */
internal fun noteText(html: String): String? {
    val text =
        HtmlCompat
            .fromHtml(html, HtmlCompat.FROM_HTML_MODE_COMPACT)
            .lines()
            .map { it.trim(*NOTE_EDGES) }
            .filter { it.isNotEmpty() }
            .joinToString("\n")
    return text.takeIf { it.length <= MAX_NOTE_CHARS && NOTE_WORD.containsMatchIn(it) }
}

/** Spaces, the mark that stands for a picture, and the arrows of a link back to the text. */
private val NOTE_EDGES = charArrayOf(' ', '\u00a0', '\t', '\ufffc', '\u21a9', '\u2191', '\u2934', '\ufe0e', '\ufe0f')
private val NOTE_WORD = Regex("\\p{L}{2}")
private const val MAX_NOTE_CHARS = 8_000

private fun pdfMount(
    book: ReadiumBook,
    locator: Locator?,
    prefs: ReaderPrefs,
    session: ReaderSession,
): Mount {
    val marks =
        whenMarked {
            object : PdfiumEngineProvider.Listener {
                override fun onConfigurePdfView(configurator: PDFView.Configurator) {
                    var first = true
                    configurator.onDraw { _, _, _, _ ->
                        if (first) markDrawn { "book.drawn" }
                        first = false
                    }
                }
            }
        }
    val factory = PdfNavigatorFactory(book.publication, PdfiumEngineProvider(listener = marks))
    val fragmentFactory = factory.createFragmentFactory(initialLocator = locator, initialPreferences = prefs.toPdfPreferences())
    val fragment =
        fragmentFactory.instantiate(
            org.readium.r2.navigator.pdf.PdfNavigatorFragment::class.java.classLoader!!,
            org.readium.r2.navigator.pdf.PdfNavigatorFragment::class.java.name,
        )

    @Suppress("UNCHECKED_CAST")
    val navigator = fragment as org.readium.r2.navigator.pdf.PdfNavigatorFragment<*, org.readium.adapter.pdfium.navigator.PdfiumPreferences>
    return object : Mount(fragment) {
        override fun onViewCreated(
            fragment: Fragment,
            scope: CoroutineScope,
            prefs: () -> ReaderPrefs,
            systemDark: () -> Boolean,
            onPosition: (BookPosition) -> Unit,
        ) {
            wire(navigator, navigator, book, session, scope, fragment, onPosition)
            fragment.viewLifecycleOwner.lifecycleScope.launch {
                navigator.currentLocator.collect { session.showedPage(it.locations.position ?: 1, book.positionCount) }
            }
            submit(prefs(), systemDark())
        }

        override fun submit(
            prefs: ReaderPrefs,
            systemDark: Boolean,
        ) {
            if (fragment.isAdded) navigator.submitPreferences(prefs.toPdfPreferences())
        }
    }
}

/**
 * How a place of a file is a place in the whole book, without asking the page: the voice is followed also while the
 * book is not on screen.
 */
private suspend fun placesOf(book: ReadiumBook): (String, Double) -> BookPosition? {
    val starts =
        book.publication
            .positionsByReadingOrder()
            .map { it.firstOrNull()?.locations?.totalProgression }
    return { href, progression ->
        val index = book.publication.chapterLink(href)?.let { book.publication.readingOrder.indexOf(it) } ?: -1
        starts.getOrNull(index)?.let { from ->
            val end = starts.drop(index + 1).firstNotNullOfOrNull { it } ?: 1.0
            BookPosition(
                href = href,
                type = BookPosition.EPUB_TYPE,
                progression = progression,
                totalProgression = from + (end - from) * progression,
            )
        }
    }
}

/**
 * Tells the session about each screen of an EPUB: the words on it are the chapter's times the screen's share of the
 * chapter (Readium does not give the text shown), which the page itself says.
 */
private suspend fun timeScreens(
    navigator: EpubNavigatorFragment,
    book: ReadiumBook,
    session: ReaderSession,
    scrolled: () -> Boolean,
) {
    // Where each chapter starts, as a part of the book, and the end.
    val starts =
        book.publication
            .positionsByReadingOrder()
            .map { it.firstOrNull()?.locations?.totalProgression }
    navigator.currentLocator.collectLatest { locator ->
        // The page is not laid out at once after a turn.
        delay(TURN_SETTLES_MS)
        val scroll = scrolled()
        val answer =
            navigator.evaluateJavascript(if (scroll) SCROLLED_SCREEN else PAGED_SCREEN)?.trim('"')?.split(' ')
        val share = answer?.getOrNull(0)?.toDoubleOrNull()
        val chapterWords = answer?.getOrNull(1)?.toDoubleOrNull()
        val index = book.publication.readingOrder.indexOfFirstWithHref(locator.href)
        val start = index?.let(starts::getOrNull)
        val screen =
            start?.let { from ->
                val end = starts.drop(index + 1).firstNotNullOfOrNull { it } ?: 1.0
                Screen.of(from, end, locator.locations.progression, share)
            }
        val words = if (share != null && chapterWords != null) (chapterWords * share).roundToInt() else null
        val key = "${locator.href}:${((locator.locations.progression ?: 0.0) * 10_000).roundToInt()}"
        session.showed(key, words, screen, scroll)
    }
}

/**
 * The words of the chapter, counted once for all of its screens: they are the same at every turn, and a chapter can be a
 * whole book in one file.
 */
private const val WORDS =
    "(document.body?document.body.moreaderWords=document.body.moreaderWords||" +
        "document.body.textContent.split(/\\s+/).filter(Boolean).length:0)"
internal const val PAGED_SCREEN =
    "Math.min(1,window.innerWidth/document.scrollingElement.scrollWidth)+' '+$WORDS"
private const val SCROLLED_SCREEN =
    "Math.min(1,window.innerHeight/document.scrollingElement.scrollHeight)+' '+$WORDS"

/** Connects a Readium navigator to the session: progress, taps, table of contents and commands. */
private fun <N> wire(
    navigator: N,
    configurable: Configurable<*, *>,
    book: ReadiumBook,
    session: ReaderSession,
    scope: CoroutineScope,
    fragment: Fragment,
    onPosition: (BookPosition) -> Unit,
    /** True: the tapped element is a picture, and it is taken care of. */
    onElement: (TargetElement, PageAction) -> Boolean = { _, _ -> false },
    beforeTurn: () -> Unit = {},
) where N : OverflowableNavigator {
    val turns = PageTurns(navigator, fragment.requireContext(), beforeTurn)
    val owner: LifecycleOwner = fragment.viewLifecycleOwner
    session.toc = book.toc
    session.title = book.title ?: session.title
    session.fixedLayout = book.publication.metadata.layout == org.readium.r2.shared.publication.Layout.FIXED
    session.loading = false

    session.commands =
        object : ReaderCommands {
            override fun next() {
                mark { "book.turn" }
                session.asked()
                turns.next()
            }

            override fun previous() {
                session.asked()
                turns.previous()
            }

            override fun goTo(entry: TocEntry) {
                session.asked()
                book.linkOf(entry)?.let { navigator.go(it, animated = false) }
            }

            override fun goToFraction(fraction: Float) {
                session.asked()
                scope.launch { book.publication.locateProgression(fraction.toDouble().coerceIn(0.0, 1.0))?.let { navigator.go(it) } }
            }

            override fun goTo(position: BookPosition) {
                session.asked()
                scope.launch { position.toReadiumLocator(book.publication, book.format)?.let { navigator.go(it) } }
            }
        }

    navigator.addInputListener(
        object : InputListener {
            override fun onTap(event: TapEvent): Boolean {
                // A tap while text is selected only drops the selection.
                if (session.selection != null) {
                    session.commands?.clearSelection()
                    return true
                }
                val width = navigator.publicationView.width.toFloat()
                val action = tapAction(event.point.x, width, session.rtl)
                if (event.targetElement?.let { onElement(it, action) } == true) return true
                session.handle(action)
                return true
            }
        },
    )

    owner.lifecycleScope.launch {
        navigator.overflow.collect { session.rtl = it.readingProgression == ReadingProgression.RTL }
    }
    owner.lifecycleScope.launch {
        var first: BookPosition? = null
        navigator.currentLocator.collect { locator ->
            val position = locator.toBookPosition(book.format, book.positionCount)
            session.fraction = (position.totalProgression ?: 0.0).toFloat()
            session.position = position
            markDrawn { "book.at ${((position.totalProgression ?: 0.0) * 100_000).toInt()} page=${position.position}" }
            session.chapter = locator.title?.takeIf { it.isNotBlank() }
            if (book.format == BookFormat.Pdf) {
                val page = locator.locations.position ?: 1
                session.pageLabel = "$page / ${book.positionCount}"
            }
            // The first locator is where the book opened: nothing was read yet, nothing to save.
            if (first == null) {
                first = position
            } else if (position != first) {
                onPosition(position)
            }
        }
    }
}
