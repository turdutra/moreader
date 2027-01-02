package app.moreader.feature.reader.web

import android.view.ViewGroup
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalLifecycleOwner
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import app.moreader.feature.reader.BookFormat
import app.moreader.feature.reader.BookNote
import app.moreader.feature.reader.OwnFont
import app.moreader.feature.reader.R
import app.moreader.feature.reader.ReaderCommands
import app.moreader.feature.reader.ReaderError
import app.moreader.feature.reader.ReaderPalette
import app.moreader.feature.reader.ReaderSession
import app.moreader.feature.reader.Screen
import app.moreader.feature.reader.foliateHint
import app.moreader.feature.reader.locator.BookPosition
import app.moreader.feature.reader.marks.ReaderMark
import app.moreader.feature.reader.marks.SearchHit
import app.moreader.feature.reader.marks.SearchState
import app.moreader.feature.reader.picture.BookPictures
import app.moreader.feature.reader.picture.TappedPicture
import app.moreader.feature.reader.prefs.ReaderPrefs
import app.moreader.feature.reader.speech.AndroidVoicebox
import app.moreader.feature.reader.speech.SentenceSource
import app.moreader.feature.reader.speech.SentenceSpeech
import app.moreader.feature.reader.speech.SpokenSentence
import app.moreader.marks.markDrawn
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.JsonPrimitive
import java.io.File

/** The page as the text source of reading aloud. */
private fun pageSentences(run: (String) -> Unit): SentenceSource =
    object : SentenceSource {
        override fun start(request: Int) = run(FoliateCommands.speakStart(request))

        override fun next(request: Int) = run(FoliateCommands.speakNext(request))

        override fun previous(request: Int) = run(FoliateCommands.speakPrevious(request))

        override fun mark(id: String) = run(FoliateCommands.speakMark(id))

        override fun stop() = run(FoliateCommands.speakStop())
    }

/**
 * The reader for MOBI, AZW3 and FB2: foliate-js in a locked-down WebView (see [ReaderWebView]). The
 * page tells us about the book and the position; we tell it what to do with `evaluateJavascript`.
 */
@Composable
internal fun FoliateReaderHost(
    file: File,
    format: BookFormat,
    sourceName: String,
    start: BookPosition?,
    prefs: ReaderPrefs,
    session: ReaderSession,
    onPosition: (BookPosition) -> Unit,
    modifier: Modifier = Modifier,
    ownFonts: List<OwnFont> = emptyList(),
    /** A picture of the book was tapped. */
    onPicture: (TappedPicture) -> Unit = {},
) {
    val context = LocalContext.current
    val unsafeNote = stringResource(R.string.reader_unsafe_section)
    val systemDark = isSystemInDarkTheme()
    val latestPrefs by rememberUpdatedState(prefs)
    val latestDark by rememberUpdatedState(systemDark)
    val latestFonts by rememberUpdatedState(ownFonts)
    val latestPicture by rememberUpdatedState(onPicture)
    val latestOnPosition by rememberUpdatedState(onPosition)
    var opened by remember(file) { mutableStateOf(false) }
    val holder = remember(file) { arrayOfNulls<ReaderWebView.Session>(1) }
    val background = ReaderPalette.of(prefs.theme, systemDark).background

    fun run(js: String) {
        holder[0]?.webView?.evaluateJavascript(js, null)
    }

    val first = remember(file) { arrayOfNulls<BookPosition>(1) }
    val speech = remember(file) { arrayOfNulls<SentenceSpeech>(1) }
    val searches = remember(file) { intArrayOf(0) }
    val build = remember { session.build }

    if (!remember(file) { webViewsWork() }) {
        SideEffect {
            session.loading = false
            session.error = ReaderError.WebViewTooOld
        }
        return
    }

    AndroidView(
        modifier = modifier.fillMaxSize(),
        factory = {
            val created =
                ReaderWebView.create(
                    context = context,
                    bookFile = file,
                    mimeType = format.foliateHint(sourceName).mimeType,
                    background = background,
                    onEvent = { event ->
                        when (event) {
                            FoliateEvent.Ready -> {
                                // What the page said is delivered later, also to a reader that was left meanwhile.
                                val path = holder[0]?.bookPath ?: return@create
                                run(
                                    FoliateCommands.open(
                                        path,
                                        format.foliateHint(sourceName),
                                        start,
                                        latestPrefs,
                                        latestDark,
                                        unsafeNote = unsafeNote,
                                        ownFonts = latestFonts,
                                    ),
                                )
                            }

                            is FoliateEvent.Opened -> {
                                if (event.title.isNotBlank()) session.title = event.title
                                session.toc = event.toc
                                session.rtl = event.rtl
                                session.fixedLayout = event.fixedLayout
                                session.language = event.language
                                session.loading = false
                                markDrawn { "book.drawn" }
                                opened = true
                                session.speech = {
                                    speech[0]?.close()
                                    val source = pageSentences(::run)
                                    SentenceSpeech(
                                        source = source,
                                        title = session.title,
                                        speed = 1f,
                                        voicebox = { AndroidVoicebox(context, session.language, it) },
                                    ).also { speech[0] = it }
                                }
                            }

                            is FoliateEvent.Relocated -> {
                                session.fraction = event.totalProgression.toFloat()
                                session.chapter = event.title
                                val position =
                                    BookPosition(
                                        href = event.href,
                                        type = BookPosition.EPUB_TYPE,
                                        title = event.title,
                                        progression = event.progression,
                                        totalProgression = event.totalProgression,
                                        cfi = event.cfi,
                                    )
                                session.position = position
                                val screen =
                                    event.sectionStart?.let { from ->
                                        event.sectionEnd?.let { Screen.of(from, it, event.progression, event.screenSize) }
                                    }
                                session.showed(event.cfi ?: event.totalProgression.toString(), event.words, screen, event.scrolled)
                                // The first position is where the book opened: nothing was read yet.
                                if (first[0] == null) {
                                    first[0] = position
                                } else if (position != first[0]) {
                                    latestOnPosition(position)
                                }
                            }

                            is FoliateEvent.Action -> {
                                session.handle(event.action)
                            }

                            is FoliateEvent.ExternalLink -> {
                                session.externalUrl = event.url
                            }

                            is FoliateEvent.Link -> {
                                val go = { run(FoliateCommands.goToHref(event.href)) }
                                val jump = {
                                    session.jump()
                                    go()
                                }
                                session.followed(event.note?.let { BookNote(it, jump.takeUnless { event.hidden }) })
                                if (event.note == null) go()
                            }

                            is FoliateEvent.Failed -> {
                                session.loading = false
                                session.error = event.toReaderError()
                            }

                            is FoliateEvent.Selected -> {
                                session.selection = event.selection
                            }

                            FoliateEvent.SelectionCleared -> {
                                session.selection = null
                            }

                            is FoliateEvent.Picture -> {
                                latestPicture(
                                    TappedPicture(event.alt) {
                                        withContext(Dispatchers.IO) {
                                            BookPictures.find(file, format == BookFormat.Fb2, event.size, event.sha256)
                                        }
                                    },
                                )
                            }

                            is FoliateEvent.MarkTapped -> {
                                session.tappedMark = event.id
                            }

                            is FoliateEvent.SearchResults -> {
                                if (event.request == searches[0]) {
                                    val hits = session.search.hits + event.hits
                                    session.search =
                                        session.search.copy(
                                            hits = hits.take(SearchState.MAX_HITS),
                                            truncated = hits.size >= SearchState.MAX_HITS,
                                        )
                                }
                            }

                            is FoliateEvent.SearchDone -> {
                                if (event.request == searches[0]) {
                                    session.search = session.search.copy(running = false, failed = event.failed)
                                }
                            }

                            is FoliateEvent.Sentences -> {
                                speech[0]?.deliver(event.request, event.sentences.map { SpokenSentence(it.id, it.text) })
                            }
                        }
                    },
                    onExternalLink = { session.externalUrl = it },
                    onGone = { session.rendererGone(build) },
                    ownFonts = { latestFonts },
                )
            holder[0] = created
            created.webView.layoutParams = ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
            if (!created.messagesSupported) {
                session.loading = false
                session.error = ReaderError.WebViewTooOld
            } else {
                created.webView.loadUrl(ReaderWebView.PAGE_URL)
            }
            session.commands =
                object : ReaderCommands {
                    override fun next() = run(FoliateCommands.next())

                    override fun previous() = run(FoliateCommands.prev())

                    override fun goTo(entry: TocEntry) = run(FoliateCommands.goToHref(entry.href))

                    override fun goToFraction(fraction: Float) = run(FoliateCommands.goToFraction(fraction.toDouble()))

                    override fun goTo(position: BookPosition) = run(FoliateCommands.goToPosition(position))

                    override fun showMarks(marks: List<ReaderMark>) = run(FoliateCommands.setMarks(marks))

                    override fun goToMark(mark: ReaderMark) {
                        val position = mark.position ?: return
                        val cfi = position.cfi
                        run(if (cfi != null) FoliateCommands.goToCfi(cfi) else FoliateCommands.goToPosition(position))
                    }

                    override fun clearSelection() {
                        session.selection = null
                        run(FoliateCommands.clearSelection())
                    }

                    override fun search(query: String) {
                        searches[0]++
                        session.search = SearchState(query = query, running = true)
                        run(FoliateCommands.search(searches[0], query))
                    }

                    override fun clearSearch() {
                        searches[0]++
                        session.search = SearchState()
                        run(FoliateCommands.clearSearch())
                    }

                    override fun showHit(hit: SearchHit) {
                        val cfi = (hit.target["cfi"] as? JsonPrimitive)?.content ?: return
                        run(FoliateCommands.goToCfi(cfi))
                    }
                }
            created.webView
        },
        onRelease = { view ->
            speech[0]?.end()
            speech[0] = null
            session.speech = null
            session.commands = null
            holder[0] = null
            (view.parent as? ViewGroup)?.removeView(view)
            view.stopLoading()
            view.destroy()
        },
    )

    LaunchedEffect(prefs, systemDark, opened, ownFonts) {
        if (opened) run(FoliateCommands.apply(prefs, systemDark, ownFonts))
    }

    val lifecycle = LocalLifecycleOwner.current.lifecycle
    DisposableEffect(lifecycle) {
        val observer =
            LifecycleEventObserver { _, event ->
                when (event) {
                    // Reading aloud goes on in the background and asks the page for the next sentences.
                    Lifecycle.Event.ON_PAUSE -> if (speech[0]?.state?.value?.playing != true) holder[0]?.webView?.onPause()

                    Lifecycle.Event.ON_RESUME -> holder[0]?.webView?.onResume()

                    else -> Unit
                }
            }
        lifecycle.addObserver(observer)
        onDispose { lifecycle.removeObserver(observer) }
    }
}

/** Our words for the errors the page names; its own words for the rest. */
private fun FoliateEvent.Failed.toReaderError(): ReaderError =
    when (code) {
        FoliateEvent.Failed.UNREADABLE -> {
            ReaderError.Resource(R.string.reader_error_file_unreadable)
        }

        FoliateEvent.Failed.UNAVAILABLE -> {
            ReaderError.Resource(R.string.reader_error_file_unavailable, listOf(detail))
        }

        FoliateEvent.Failed.CANNOT_OPEN -> {
            if (detail.isEmpty()) {
                ReaderError.Resource(R.string.reader_error_cannot_open)
            } else {
                ReaderError.Resource(R.string.reader_error_cannot_open_why, listOf(detail))
            }
        }

        else -> {
            ReaderError.Message(message)
        }
    }
