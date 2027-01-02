package app.moreader.feature.reader

import android.content.ActivityNotFoundException
import android.content.Intent
import android.media.AudioManager
import android.os.Build
import android.view.KeyEvent
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.List
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalLifecycleOwner
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.core.net.toUri
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.repeatOnLifecycle
import app.moreader.feature.reader.locator.BookPosition
import app.moreader.feature.reader.marks.HighlightColor
import app.moreader.feature.reader.marks.ReaderClips
import app.moreader.feature.reader.marks.ReaderMark
import app.moreader.feature.reader.marks.ReaderNotes
import app.moreader.feature.reader.marks.ReaderSelection
import app.moreader.feature.reader.marks.bookmarkAt
import app.moreader.feature.reader.pdf.PdfGuard
import app.moreader.feature.reader.pdf.PdfReaderHost
import app.moreader.feature.reader.pdf.PdfSupport
import app.moreader.feature.reader.pdf.PdfViewFailed
import app.moreader.feature.reader.pdf.blamesView
import app.moreader.feature.reader.picture.PictureViewer
import app.moreader.feature.reader.picture.TappedPicture
import app.moreader.feature.reader.prefs.ReaderPrefs
import app.moreader.feature.reader.readium.ReadiumBook
import app.moreader.feature.reader.readium.ReadiumReaderHost
import app.moreader.feature.reader.speech.ReadAloud
import app.moreader.feature.reader.speech.ReadAloudState
import app.moreader.feature.reader.speech.ReadiumSpeech
import app.moreader.feature.reader.web.FoliateReaderHost
import app.moreader.feature.reader.web.TocEntry
import app.moreader.feature.reader.web.webViewsWork
import app.moreader.marks.VoiceSteering
import app.moreader.marks.steerVoice
import app.moreader.marks.timed
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.emptyFlow
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull
import org.readium.r2.shared.util.Try
import java.io.File
import java.io.IOException

/**
 * A book on the device, ready to open. The app downloads it with its own HTTP client. Two that name the same file are the
 * same book: the screen that describes it anew when a setting changes must not have it opened again from the start.
 */
data class ReaderBook(
    val file: File,
    val format: BookFormat,
    val title: String,
    /** The file's name on the server (`story.fb2.zip`): a zipped FB2 is only recognised by it. */
    val sourceName: String = format.fileName,
    /** Not all of the book is here yet; [file] is where it will be. */
    val arriving: ArrivingFile? = null,
) {
    /** Tells this book from another one: what reading aloud is tied to. */
    val key: String get() = file.path
}

/** The position another device saved after ours, offered to the reader ("jump to it?"). */
data class NewerPosition(
    val position: BookPosition,
    /** The device that wrote it, when the server still knows it. */
    val deviceName: String?,
)

/** "You listened on, to about here" (ADR 0040). */
data class InStepQuestion(
    val position: BookPosition,
    /** The words of the place; empty when there are none. */
    val title: String,
    /** "Read from where you stopped listening" was chosen: gone to without asking. */
    val asked: Boolean = false,
)

object ReaderTags {
    const val IN_STEP_DIALOG = "reader-in-step-dialog"
    const val ROOT = "reader-root"
    const val TOP_BAR = "reader-top-bar"
    const val BOTTOM_BAR = "reader-bottom-bar"
    const val SLIDER = "reader-slider"
    const val BACK = "reader-back"
    const val CONTENTS = "reader-contents"
    const val SETTINGS = "reader-settings-button"
    const val ERROR = "reader-error"
    const val NEWER_DIALOG = "reader-newer-dialog"
    const val EXTERNAL_DIALOG = "reader-external-dialog"
    const val BOOKMARK = "reader-bookmark"
    const val CLIPS = "reader-clips"
    const val SAVE_PAGE = "reader-save-page"
    const val SAVE_REGION = "reader-save-region"
    const val CLIP_LIST = "reader-clip-list"
    const val RETURN = "reader-return"
    const val SEARCH = "reader-search-button"
    const val MARKS = "reader-marks-button"
    const val READ_ALOUD = "reader-read-aloud"
    const val ON_ITS_WAY = "reader-on-its-way"
    const val WAY_BACK = "reader-way-back"
    const val LOOKING = "reader-looking"
    const val KEEP_PLACE = "reader-keep-place"
    const val NOTE = "reader-footnote"
    const val GO_TO_NOTE = "reader-go-to-note"
    const val SIMPLE_PDF_NOTICE = "reader-simple-pdf-notice"
    const val TRY_NEW_PDF = "reader-try-new-pdf"
}

/**
 * The ebook reader screen: EPUB and PDF through Readium, MOBI/AZW3/FB2 through foliate-js (ADR 0013),
 * with one set of bars, table of contents, settings and progress bar for all of them.
 *
 * It knows nothing about the server. [onPosition] gets every new position (the app debounces and
 * saves it), [onFlush] is called when the screen pauses or closes so the last one is not lost, and
 * [newer] is a position another device saved while this one was open.
 *
 * Highlights and bookmarks show when [notes] is given, the dictionary and translation of a selection when [lookup] is,
 * and "read aloud" when [readAloud] is and the engine can. A PDF has these only in the new view (`pdf/`, ADR 0039, 9);
 * the simple one (Readium) takes bookmarks only.
 * Clippings are offered when [clips] is given; [spot] is where a clipping was taken, gone to and marked for a moment.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun BookReader(
    book: ReaderBook,
    start: BookPosition?,
    prefs: ReaderPrefs,
    onPrefsChange: (ReaderPrefs) -> Unit,
    onPosition: (BookPosition) -> Unit,
    onFlush: () -> Unit,
    onExit: () -> Unit,
    modifier: Modifier = Modifier,
    newer: NewerPosition? = null,
    onNewerAnswer: (accept: Boolean) -> Unit = {},
    /** The question was waved away (back, a tap outside): no answer. */
    onNewerDismiss: () -> Unit = {},
    notes: ReaderNotes? = null,
    lookup: SelectionLookup? = null,
    readAloud: ReadAloud? = null,
    clips: ReaderClips? = null,
    spot: JsonObject? = null,
    /** Called whenever the user turns or moves through the book themselves (taps, swipes, slider, contents). */
    onUserTurn: () -> Unit = {},
    /** Visiting a clipping: where the user really is, offered as "Back to where I was". */
    returnTo: BookPosition? = null,
    onReturn: () -> Unit = {},
    /** Read aloud was started on this book. */
    onReadAloud: () -> Unit = {},
    /** Something failed that the reader got over; the app notes it in the crash reports. */
    onProblem: (Throwable) -> Unit = {},
    /** Each screen that is shown, for timing what is read. */
    onPage: (ReaderPage) -> Unit = {},
    /** "12 min left in chapter", shown with the place. */
    timeLeft: String? = null,
    ownFonts: OwnFonts? = null,
    /** "Only for this book"; null: not offered. */
    onlyThisBook: Boolean? = null,
    onOnlyThisBook: (Boolean) -> Unit = {},
    /** "Just look": nothing of this sitting is kept, until this is called. Null: it is a normal reading. */
    onKeepPlace: (() -> Unit)? = null,
    /** The audiobook of this book was used later and is somewhere else. */
    inStep: InStepQuestion? = null,
    onInStepAnswer: (accept: Boolean) -> Unit = {},
    /** Waved away: no answer. */
    onInStepDismiss: () -> Unit = {},
    /** "Listen": the audiobook of this book, with the page going along (EPUB only). */
    voice: VoiceFollow? = null,
) {
    val systemDark = isSystemInDarkTheme()
    val colors = ReaderPalette.of(prefs.theme, systemDark)
    val session = remember(book) { ReaderSession(book.format, book.title) }
    val latestTurn by rememberUpdatedState(onUserTurn)
    val listening = voice?.takeIf { book.format == BookFormat.Epub }
    session.userTurn = {
        latestTurn()
        listening?.letGo()
    }
    session.visitedFrom = returnTo
    val latestPage by rememberUpdatedState(onPage)
    LaunchedEffect(session) { snapshotFlow { session.page }.filterNotNull().collect { latestPage(it) } }
    var showContents by remember { mutableStateOf(false) }
    var showSettings by remember { mutableStateOf(false) }
    var showMarks by remember { mutableStateOf(false) }
    var showSearch by remember { mutableStateOf(false) }
    var hitIndex by remember { mutableStateOf<Int?>(null) }
    var noteFor by remember { mutableStateOf<ReaderSelection?>(null) }
    var editing by remember { mutableStateOf<String?>(null) }
    var refused by remember { mutableStateOf<String?>(null) }
    var picture by remember(book) { mutableStateOf<TappedPicture?>(null) }
    val fonts = ownFonts?.fonts.orEmpty()
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val marks by remember(notes) { notes?.marks ?: emptyFlow() }.collectAsStateWithLifecycle(emptyList())
    val aloudState by remember(readAloud) { readAloud?.state ?: MutableStateFlow(ReadAloudState()) }
        .collectAsStateWithLifecycle()
    val aloud = aloudState.takeIf { it.bookKey == book.key }
    val clipCount by remember(clips) { clips?.count ?: emptyFlow() }.collectAsStateWithLifecycle(0)
    val flashing = spotMark(session, spot)

    // Which view shows a PDF (ADR 0039, 9): the simple one, unless the user chose the new one, the phone can run it and it
    // did not fail with this file.
    val pdfOffered = book.format == BookFormat.Pdf && remember { PdfSupport.available() }
    val guard = remember(context) { PdfGuard(File(context.noBackupFilesDir, PDF_GUARD_DIR)) }
    var verdict by remember(book.file) { mutableStateOf<PdfGuard.Verdict?>(null) }
    LaunchedEffect(book.file, pdfOffered) {
        if (pdfOffered) verdict = withContext(Dispatchers.IO) { guard.check(book.file) }
    }
    var fellBack by remember(book.file) { mutableStateOf(false) }
    var said by remember(book.file) { mutableStateOf(false) }
    val simplePdf = !prefs.newPdfView || verdict?.simple == true || fellBack
    val newPdf = pdfOffered && !simplePdf && verdict != null
    // Nothing is opened until it is known with which of the two, and with which fonts.
    val deciding = (pdfOffered && prefs.newPdfView && verdict == null) || ownFonts?.known == false

    fun useNewPdf(new: Boolean) {
        if (new) {
            guard.tryAgain(book.file)
            verdict = PdfGuard.Verdict(simple = false, say = false)
            fellBack = false
        }
        onPrefsChange(prefs.copy(newPdfView = new))
    }
    LaunchedEffect(newPdf) { hitIndex = null }

    fun save(add: suspend (ReaderNotes) -> String?) {
        val target = notes ?: return
        scope.launch { refused = add(target) }
    }

    fun endSearch() {
        hitIndex = null
        session.commands?.clearSearch()
    }

    fun showHit(index: Int) {
        val hit = session.search.hits.getOrNull(index) ?: return
        session.jump()
        hitIndex = index
        session.commands?.showHit(hit)
    }

    LaunchedEffect(session.commands, marks, flashing) { session.commands?.showMarks(marks + listOfNotNull(flashing)) }
    LaunchedEffect(session.commands, aloud?.speech?.sentence) { session.commands?.showSentence(aloud?.speech?.sentence) }
    var voiceState by remember(listening) { mutableStateOf(VoiceState()) }
    // The test app is steered by tools/perf.py; in every other build this is nothing.
    steerVoice {
        VoiceSteering(
            listen = {
                val offers = voiceState.offered
                if (offers) listening?.listen(session.position)
                offers
            },
            toggle = { listening?.toggle() },
        )
    }
    val shownIn = LocalLifecycleOwner.current
    // Only while the reader is shown: with the screen off no page is turned; shown again it goes to the voice.
    LaunchedEffect(listening, shownIn) {
        val follow = listening ?: return@LaunchedEffect
        shownIn.repeatOnLifecycle(Lifecycle.State.STARTED) { follow.state.collect { voiceState = it } }
    }
    LaunchedEffect(listening, session.placeOf) { session.placeOf?.let { listening?.opened(it) } }
    LaunchedEffect(session.commands, session.loading, voiceState.on, voiceState.following, voiceState.sentence) {
        val commands = session.commands ?: return@LaunchedEffect
        if (session.loading) return@LaunchedEffect
        shownIn.repeatOnLifecycle(Lifecycle.State.STARTED) {
            commands.showVoice(voiceState.sentence.takeIf { voiceState.on }, turn = voiceState.following) {
                listening?.positionNow() ?: 0.0
            }
        }
    }
    LaunchedEffect(session.tappedMark) {
        session.tappedMark?.let {
            editing = it
            session.tappedMark = null
        }
    }

    // Saves what is waiting when the screen pauses, and again when it goes away.
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    DisposableEffect(lifecycle) {
        val observer = LifecycleEventObserver { _, event ->
            if (event == Lifecycle.Event.ON_PAUSE ||
                event == Lifecycle.Event.ON_STOP
            ) {
                onFlush()
            }
        }
        lifecycle.addObserver(observer)
        onDispose {
            lifecycle.removeObserver(observer)
            onFlush()
        }
    }
    BackHandler {
        when {
            showSettings -> showSettings = false
            showContents -> showContents = false
            session.selection != null -> session.commands?.clearSelection()
            hitIndex != null -> endSearch()
            else -> onExit()
        }
    }
    VolumeKeysEffect(session, prefs.volumeKeys, speaking = aloud?.speech?.playing == true || voiceState.playing)
    SystemBarsEffect(
        hidden = !session.chromeVisible && !showSettings && !showContents && !showMarks && !showSearch,
        keepScreenOn = prefs.keepScreenOn,
    )

    MaterialTheme(colorScheme = chromeColorScheme(colors)) {
        Box(
            modifier
                .fillMaxSize()
                .background(Color(colors.background))
                .testTag(ReaderTags.ROOT),
        ) {
            // Swipes happen inside the engines' views: a drag over the page is seen here on its way down to them. Around
            // the page only: dragging the slider is not turning a page.
            Box(
                Modifier.fillMaxSize().pointerInput(session) {
                    awaitEachGesture {
                        val down = awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
                        var dragged = false
                        do {
                            val event = awaitPointerEvent(PointerEventPass.Initial)
                            val finger = event.changes.firstOrNull { it.id == down.id }
                            if (finger != null && (finger.position - down.position).getDistance() > viewConfiguration.touchSlop * 2) {
                                session.turned()
                                dragged = true
                            }
                        } while (event.changes.any { it.pressed })
                        if (dragged) session.asked()
                    }
                },
            ) {
                if (!session.gaveUp && !deciding) {
                    // Readium takes the fonts of a book when it opens it: another set of them is another opening.
                    val served = if (book.format == BookFormat.Epub) fonts.map { it.id } else emptyList()
                    key(session.build, served, newPdf) {
                        // Built again (its web views were gone, a font came, the other PDF view was chosen): where the reader was,
                        // not where the book opened.
                        val from = remember { session.position ?: start }
                        when (book.format.engine) {
                            ReaderEngine.Readium -> {
                                if (newPdf && Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                                    PdfReaderHost(
                                        book.file,
                                        from,
                                        session,
                                        colors.background,
                                        guard,
                                        onPosition,
                                        onFailed = { error ->
                                            if (!fellBack) {
                                                fellBack = true
                                                if (blamesView(error)) {
                                                    guard.failed(book.file)
                                                    onProblem(PdfViewFailed(error))
                                                }
                                            }
                                        },
                                    )
                                } else {
                                    ReadiumBookHost(book, from, prefs, session, onPosition, fonts) { picture = it }
                                }
                            }

                            ReaderEngine.Foliate -> {
                                FoliateReaderHost(
                                    book.file,
                                    book.format,
                                    book.sourceName,
                                    from,
                                    prefs,
                                    session,
                                    onPosition,
                                    ownFonts = fonts,
                                    onPicture = { picture = it },
                                )
                            }
                        }
                    }
                }
            }

            if (session.loading && session.error == null) {
                Column(
                    Modifier.align(Alignment.Center),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    CircularProgressIndicator()
                    Text(stringResource(R.string.reader_loading), color = MaterialTheme.colorScheme.onBackground)
                }
            }
            if (!session.loading && session.error == null) {
                book.arriving?.let { PageOnItsWay(it, session, Modifier.align(Alignment.Center)) }
            }
            session.error?.let { error -> ErrorState(error, onExit, Modifier.align(Alignment.Center)) }
            // After a jump the button is over the page until a page is turned, then in the bottom bar.
            val jumped = session.jumpedFrom?.takeIf { session.justJumped && !session.chromeVisible && it != session.position }
            if ((returnTo ?: jumped) != null && !session.loading) {
                OutlinedButton(
                    onClick = {
                        if (returnTo != null) {
                            session.commands?.goTo(returnTo)
                            onReturn()
                        } else {
                            session.wayBack()?.let { session.commands?.goTo(it) }
                        }
                    },
                    colors = ButtonDefaults.outlinedButtonColors(containerColor = MaterialTheme.colorScheme.surface),
                    modifier =
                        Modifier
                            .align(Alignment.TopCenter)
                            .windowInsetsPadding(WindowInsets.statusBars)
                            .padding(top = 64.dp)
                            .testTag(ReaderTags.RETURN),
                ) { Text(stringResource(R.string.reader_return_place)) }
            }

            if (onKeepPlace != null && !session.loading && session.error == null && !session.chromeVisible) {
                LookingLine(onKeepPlace, Modifier.align(Alignment.TopCenter).windowInsetsPadding(WindowInsets.statusBars))
            }

            AnimatedVisibility(
                visible = session.chromeVisible || session.error != null,
                modifier = Modifier.align(Alignment.TopCenter),
                enter = fadeIn(),
                exit = fadeOut(),
            ) {
                val bookmark = marks.bookmarkAt(session.position)
                Column {
                    TopBar(
                        title = session.title,
                        hasContents = session.toc.isNotEmpty() || session.loading,
                        bookmarked = bookmark != null,
                        onBookmark =
                            if (notes == null || session.position == null) {
                                null
                            } else {
                                {
                                    val at = session.position
                                    if (bookmark != null) {
                                        scope.launch { notes.remove(bookmark.id) }
                                    } else if (at != null) {
                                        save { it.bookmark(at.toJson()) }
                                    }
                                }
                            },
                        onBack = onExit,
                        onContents = { showContents = true },
                        onSettings = { showSettings = true },
                        clips = clips?.takeIf { clipCount > 0 || it.savePage != null },
                        clipCount = clipCount,
                        page = session.position?.position?.let { it - 1 },
                    )
                    onKeepPlace?.let { LookingLine(it) }
                }
            }
            val selection = session.selection
            Column(Modifier.align(Alignment.BottomCenter)) {
                if (hitIndex != null && selection == null && !showSearch) {
                    SearchBar(
                        index = hitIndex ?: 0,
                        count = session.search.hits.size,
                        onPrevious = { showHit((hitIndex ?: 0) - 1) },
                        onNext = { showHit((hitIndex ?: 0) + 1) },
                        onList = { showSearch = true },
                        onClose = ::endSearch,
                    )
                }
                if (aloud != null && selection == null) {
                    ReadAloudBar(
                        state = aloud,
                        onToggle = { readAloud?.toggle() },
                        onPrevious = { readAloud?.previous() },
                        onNext = { readAloud?.next() },
                        onSpeed = { readAloud?.setSpeed(it) },
                        onVoice = { readAloud?.setVoice(it) },
                        onStop = { readAloud?.stop() },
                    )
                } else {
                    val away = voiceState.on && !voiceState.following
                    if (away && !session.chromeVisible && selection == null && session.error == null) {
                        Surface(
                            Modifier.align(Alignment.CenterHorizontally).windowInsetsPadding(WindowInsets.navigationBars).padding(8.dp),
                            shape = MaterialTheme.shapes.extraLarge,
                            shadowElevation = 4.dp,
                        ) { BackToVoice(onBack = { listening?.back() }) }
                    }
                    AnimatedVisibility(
                        visible = session.chromeVisible && session.error == null && selection == null,
                        enter = fadeIn(),
                        exit = fadeOut(),
                    ) {
                        val speech = session.speech
                        Column {
                            if (voiceState.on) {
                                VoiceBar(
                                    state = voiceState,
                                    onToggle = { listening?.toggle() },
                                    onSpeed = { listening?.setSpeed(it) },
                                    onBack = { listening?.back() },
                                    onStop = { listening?.stop() },
                                )
                            }
                            BottomBar(
                                session = session,
                                timeLeft = timeLeft,
                                onSearch = if (session.searchable) ({ showSearch = true }) else null,
                                onMarks = if (notes != null) ({ showMarks = true }) else null,
                                onReadAloud =
                                    if (readAloud != null && (book.format != BookFormat.Pdf || speech != null)) {
                                        {
                                            val create =
                                                if (book.format == BookFormat.Epub) {
                                                    {
                                                        if (book.isHere()) {
                                                            ReadiumSpeech.create(
                                                                context.applicationContext,
                                                                book.file,
                                                                session.position,
                                                                session.title,
                                                                speed = 1f,
                                                                onStopRequested = readAloud::stop,
                                                            )
                                                        } else {
                                                            null
                                                        }
                                                    }
                                                } else {
                                                    speech
                                                }
                                            if (create != null) {
                                                onReadAloud()
                                                listening?.stop()
                                                readAloud.start(book.key, create)
                                            }
                                        }
                                    } else {
                                        null
                                    },
                                onListen =
                                    listening?.takeIf { voiceState.offered && !voiceState.on }?.let { follow ->
                                        {
                                            readAloud?.stop()
                                            session.chromeVisible = false
                                            follow.listen(session.position)
                                        }
                                    },
                            )
                        }
                    }
                }
            }
            if (selection != null) {
                SelectionPanel(
                    selection = selection,
                    language = session.language,
                    onHighlight =
                        if (notes == null) {
                            null
                        } else {
                            { color ->
                                save { it.highlight(selection.locator, color) }
                                session.commands?.clearSelection()
                            }
                        },
                    onNote = if (notes == null) null else ({ noteFor = selection }),
                    onClip =
                        clips?.let { c ->
                            {
                                scope.launch { refused = c.quote(selection.locator, null) }
                                session.commands?.clearSelection()
                            }
                        },
                    onClose = { session.commands?.clearSelection() },
                    onListenFrom =
                        listening?.takeIf { voiceState.offered }?.let { follow ->
                            {
                                val text = selection.locator["text"] as? JsonObject

                                fun part(name: String) = (text?.get(name) as? JsonPrimitive)?.contentOrNull.orEmpty()
                                readAloud?.stop()
                                follow.listenFrom(selection.text, part("before"), part("after"), session.position)
                                session.commands?.clearSelection()
                                session.chromeVisible = false
                            }
                        },
                    modifier =
                        Modifier
                            .align(if (selection.lowerHalf) Alignment.TopCenter else Alignment.BottomCenter)
                            .windowInsetsPadding(if (selection.lowerHalf) WindowInsets.statusBars else WindowInsets.navigationBars),
                    lookup = lookup,
                )
            }
        }

        if (showContents) {
            ModalBottomSheet(onDismissRequest = { showContents = false }) {
                ContentsList(session.toc) { entry ->
                    session.jump()
                    session.commands?.goTo(entry)
                    showContents = false
                    session.chromeVisible = false
                }
            }
        }
        if (showSettings) {
            ModalBottomSheet(onDismissRequest = { showSettings = false }, modifier = Modifier.testTag(ReaderSettingsTags.SHEET)) {
                ReaderSettingsContent(
                    prefs,
                    book.format,
                    session.fixedLayout,
                    onPrefsChange,
                    ownFonts = ownFonts,
                    onlyThisBook = onlyThisBook,
                    onOnlyThisBook = onOnlyThisBook,
                    newPdf = (!simplePdf).takeIf { pdfOffered },
                    onNewPdf = ::useNewPdf,
                )
            }
        }
        if (showSearch) {
            ModalBottomSheet(onDismissRequest = { showSearch = false }) {
                SearchList(
                    state = session.search,
                    onSearch = {
                        hitIndex = null
                        session.commands?.search(it)
                    },
                    onPick = {
                        showSearch = false
                        session.chromeVisible = false
                        showHit(it)
                    },
                )
            }
        }
        if (showMarks && notes != null) {
            ModalBottomSheet(onDismissRequest = { showMarks = false }) {
                MarksList(
                    marks = marks,
                    onOpen = {
                        showMarks = false
                        session.chromeVisible = false
                        session.jump()
                        session.commands?.goToMark(it)
                    },
                    onEdit = { editing = it.id },
                    onDelete = { mark -> scope.launch { notes.remove(mark.id) } },
                    onExport = {
                        showMarks = false
                        notes.export()
                    },
                )
            }
        }
        noteFor?.let { picked ->
            MarkDialog(
                title = stringResource(R.string.reader_note_new_title),
                color = HighlightColor.Yellow,
                note = "",
                onSave = { color, note ->
                    noteFor = null
                    save { it.highlight(picked.locator, color ?: HighlightColor.Yellow, note) }
                    session.commands?.clearSelection()
                },
                onDismiss = { noteFor = null },
            )
        }
        marks.firstOrNull { it.id == editing }?.let { mark ->
            MarkDialog(
                title =
                    stringResource(
                        if (mark.highlight) R.string.reader_mark_edit_title else R.string.reader_bookmark_edit_title,
                    ),
                color = mark.color.takeIf { mark.highlight },
                note = mark.note.orEmpty(),
                onSave = { color, note ->
                    editing = null
                    scope.launch { notes?.edit(mark.id, color, note) }
                },
                onDismiss = { editing = null },
                onDelete = {
                    editing = null
                    scope.launch { notes?.remove(mark.id) }
                },
                onClip =
                    clips?.takeIf { mark.highlight }?.let { c ->
                        {
                            editing = null
                            scope.launch { refused = c.quote(mark.locator, mark.id) }
                        }
                    },
            )
        }
        if (verdict?.say == true && prefs.newPdfView && !said) {
            SimplePdfNotice(onTryAgain = {
                said = true
                useNewPdf(true)
            }, onClose = { said = true })
        }
        session.note?.let { note -> NoteSheet(note, onClose = { session.note = null }) }
        refused?.let { message ->
            AlertDialog(
                onDismissRequest = { refused = null },
                title = { Text(stringResource(R.string.reader_refused_title)) },
                text = { Text(message) },
                confirmButton = { TextButton(onClick = { refused = null }) { Text(stringResource(R.string.reader_ok)) } },
            )
        }
        session.externalUrl?.let { url ->
            AlertDialog(
                modifier = Modifier.testTag(ReaderTags.EXTERNAL_DIALOG),
                onDismissRequest = { session.externalUrl = null },
                title = { Text(stringResource(R.string.reader_external_title)) },
                text = { Text(stringResource(R.string.reader_external_body, url)) },
                confirmButton = {
                    TextButton(onClick = {
                        session.externalUrl = null
                        openInBrowser(context, url)
                    }) { Text(stringResource(R.string.reader_external_open)) }
                },
                dismissButton = { TextButton(onClick = { session.externalUrl = null }) { Text(stringResource(R.string.reader_cancel)) } },
            )
        }
        picture?.let { PictureViewer(it, onClose = { picture = null }) }
        // One question at a time: another device comes first, and a visit is not interrupted.
        inStep?.takeIf { newer == null && returnTo == null && session.commands != null && !session.loading }?.let { question ->
            val go = {
                session.jump()
                session.commands?.goTo(question.position)
                onInStepAnswer(true)
            }
            if (question.asked) {
                LaunchedEffect(question) {
                    delay(SPOT_SETTLE_MS)
                    go()
                }
            } else {
                AlertDialog(
                    modifier = Modifier.testTag(ReaderTags.IN_STEP_DIALOG),
                    onDismissRequest = onInStepDismiss,
                    text = {
                        Text(
                            if (question.title.isEmpty()) {
                                stringResource(R.string.reader_in_step_listened_plain)
                            } else {
                                stringResource(R.string.reader_in_step_listened, question.title)
                            },
                        )
                    },
                    confirmButton = { TextButton(onClick = { go() }) { Text(stringResource(R.string.reader_newer_jump)) } },
                    dismissButton = {
                        TextButton(onClick = { onInStepAnswer(false) }) { Text(stringResource(R.string.reader_newer_keep)) }
                    },
                )
            }
        }
        newer?.let { offer ->
            val percent = offer.position.percent.toInt()
            AlertDialog(
                modifier = Modifier.testTag(ReaderTags.NEWER_DIALOG),
                onDismissRequest = onNewerDismiss,
                title = { Text(stringResource(R.string.reader_newer_title)) },
                text = {
                    Text(
                        if (offer.deviceName != null) {
                            stringResource(R.string.reader_newer_body, offer.deviceName, percent)
                        } else {
                            stringResource(R.string.reader_newer_body_unknown_device, percent)
                        },
                    )
                },
                confirmButton = {
                    TextButton(onClick = {
                        session.commands?.goTo(offer.position)
                        onNewerAnswer(true)
                    }) { Text(stringResource(R.string.reader_newer_jump)) }
                },
                dismissButton = { TextButton(onClick = { onNewerAnswer(false) }) { Text(stringResource(R.string.reader_newer_keep)) } },
            )
        }
    }
}

/**
 * The clipping the book was opened at, as a mark for the page, until it has been seen: gone to once. A reader that is shown
 * again (the phone was turned, another screen came and went) is where it was read on to, and going back to the clipping from
 * there would store that as the place.
 */
@Composable
internal fun spotMark(
    session: ReaderSession,
    spot: JsonObject?,
): ReaderMark? {
    var gone by rememberSaveable { mutableStateOf(false) }
    var flashing by remember(spot) {
        mutableStateOf(spot?.takeUnless { gone }?.let { ReaderMark(SPOT_ID, highlight = true, it, HighlightColor.Yellow, null) })
    }
    LaunchedEffect(session.commands != null, session.loading, spot) {
        val mark = flashing ?: return@LaunchedEffect
        val commands = session.commands ?: return@LaunchedEffect
        if (session.loading) return@LaunchedEffect
        delay(SPOT_SETTLE_MS)
        commands.goToMark(mark)
        gone = true
        session.chromeVisible = false
        delay(SPOT_FLASH_MS)
        flashing = null
    }
    return flashing
}

/** The quiet line of "Just look". */
@Composable
private fun LookingLine(
    onKeep: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Surface(
        modifier.testTag(ReaderTags.LOOKING),
        color = MaterialTheme.colorScheme.surface.copy(alpha = 0.92f),
        shape = MaterialTheme.shapes.small,
    ) {
        Row(Modifier.padding(start = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(
                stringResource(R.string.reader_just_looking),
                Modifier.weight(1f, fill = false),
                style = MaterialTheme.typography.bodySmall,
            )
            TextButton(onClick = onKeep, modifier = Modifier.testTag(ReaderTags.KEEP_PLACE)) {
                Text(stringResource(R.string.reader_keep_place), style = MaterialTheme.typography.labelMedium)
            }
        }
    }
}

/** While the reader is on screen, the volume keys turn its pages, if that is switched on and nothing plays. */
@Composable
private fun VolumeKeysEffect(
    session: ReaderSession,
    enabled: Boolean,
    speaking: Boolean,
) {
    val context = LocalContext.current
    val nowSpeaking by rememberUpdatedState(speaking)
    DisposableEffect(session, enabled) {
        val audio = context.getSystemService(AudioManager::class.java)
        var taken = 0
        val handler: (KeyEvent) -> Boolean = handler@{ event ->
            val key = event.keyCode
            // The release of a key we took is ours too, or the phone shows its volume slider.
            if (event.action == KeyEvent.ACTION_UP) return@handler (taken == key).also { if (it) taken = 0 }
            val turn = volumeTurn(key, enabled && session.error == null, nowSpeaking || audio?.isMusicActive == true)
            val commands = session.commands
            if (turn == null || commands == null) return@handler false
            taken = key
            session.turned()
            if (turn == PageTurn.Forward) commands.next() else commands.previous()
            true
        }
        ReaderKeys.handler = handler
        onDispose { if (ReaderKeys.handler === handler) ReaderKeys.handler = null }
    }
}

/** The book opens in the simple view by itself; said once, with the way back. */
@Composable
internal fun SimplePdfNotice(
    onTryAgain: () -> Unit,
    onClose: () -> Unit,
) {
    AlertDialog(
        modifier = Modifier.testTag(ReaderTags.SIMPLE_PDF_NOTICE),
        onDismissRequest = onClose,
        text = { Text(stringResource(R.string.reader_pdf_failed_note)) },
        confirmButton = {
            TextButton(onClick = onTryAgain, modifier = Modifier.testTag(ReaderTags.TRY_NEW_PDF)) {
                Text(stringResource(R.string.reader_pdf_try_again))
            }
        },
        dismissButton = { TextButton(onClick = onClose) { Text(stringResource(R.string.reader_ok)) } },
    )
}

/** A footnote or endnote, read without leaving the page. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun NoteSheet(
    note: BookNote,
    onClose: () -> Unit,
) {
    ModalBottomSheet(onDismissRequest = onClose, modifier = Modifier.testTag(ReaderTags.NOTE)) {
        Column(Modifier.padding(horizontal = 24.dp).windowInsetsPadding(WindowInsets.navigationBars)) {
            Text(stringResource(R.string.reader_footnote), style = MaterialTheme.typography.titleSmall)
            Text(
                note.text,
                Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()).padding(vertical = 12.dp),
                style = MaterialTheme.typography.bodyLarge,
            )
            note.go?.let { go ->
                TextButton(
                    onClick = {
                        onClose()
                        go()
                    },
                    modifier = Modifier.testTag(ReaderTags.GO_TO_NOTE),
                ) { Text(stringResource(R.string.reader_go_to_note)) }
            }
        }
    }
}

/** Reading aloud opens the book a second time, from its file: all of it has to be here. */
private suspend fun ReaderBook.isHere(): Boolean =
    try {
        arriving?.awaitAll()
        true
    } catch (_: IOException) {
        false
    }

/** The page the reader went to is in a part of the book that has not come yet. */
@Composable
private fun PageOnItsWay(
    arriving: ArrivingFile,
    session: ReaderSession,
    modifier: Modifier,
) {
    val waiting by arriving.waiting.collectAsStateWithLifecycle()
    val trouble by arriving.trouble.collectAsStateWithLifecycle()
    val late = session.pageAsked && waiting > 0
    // Most pages come before anybody would see that they did not.
    val said by produceState(false, late) {
        if (late) delay(PAGE_LATE_MS)
        value = late
    }
    if (!said) return
    Column(
        modifier.testTag(ReaderTags.ON_ITS_WAY),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        CircularProgressIndicator()
        Text(
            stringResource(if (trouble) R.string.reader_rest_unreachable else R.string.reader_rest_coming),
            Modifier.padding(horizontal = 32.dp),
            color = MaterialTheme.colorScheme.onBackground,
            textAlign = TextAlign.Center,
        )
    }
}

private const val PAGE_LATE_MS = 400L

/** Opens the book with Readium (off the main thread), then hands the publication to its host. */
@Composable
private fun ReadiumBookHost(
    book: ReaderBook,
    start: BookPosition?,
    prefs: ReaderPrefs,
    session: ReaderSession,
    onPosition: (BookPosition) -> Unit,
    ownFonts: List<OwnFont> = emptyList(),
    onPicture: (TappedPicture) -> Unit = {},
) {
    val context = LocalContext.current
    val opened by produceState<ReadiumBook?>(null, book) {
        if (book.format != BookFormat.Pdf && !webViewsWork()) {
            session.loading = false
            session.error = ReaderError.WebViewTooOld
            return@produceState
        }
        when (val result = timed({ "book.parse" }) { ReadiumBook.open(context, book.file, book.format, book.arriving, ownFonts) }) {
            is Try.Success -> {
                value = result.value
            }

            is Try.Failure -> {
                session.loading = false
                session.error = ReaderError.Resource(result.value.textRes, result.value.args)
            }
        }
    }
    val readiumBook = opened
    DisposableEffect(readiumBook) { onDispose { readiumBook?.close() } }
    if (readiumBook != null) {
        ReadiumReaderHost(
            readiumBook,
            start,
            prefs,
            session,
            onPosition,
            onPageLoaded = { book.arriving?.shown() },
            onPicture = onPicture,
        )
    }
}

@Composable
private fun TopBar(
    title: String,
    hasContents: Boolean,
    bookmarked: Boolean,
    onBookmark: (() -> Unit)?,
    onBack: () -> Unit,
    onContents: () -> Unit,
    onSettings: () -> Unit,
    clips: ReaderClips?,
    clipCount: Int,
    /** The page on screen (0-based), for a PDF. */
    page: Int?,
) {
    Surface(
        Modifier.fillMaxWidth().testTag(ReaderTags.TOP_BAR),
        color = MaterialTheme.colorScheme.surface.copy(alpha = 0.96f),
        shadowElevation = 2.dp,
    ) {
        Row(
            Modifier.windowInsetsPadding(WindowInsets.statusBars).padding(horizontal = 4.dp, vertical = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            IconButton(onClick = onBack, modifier = Modifier.testTag(ReaderTags.BACK)) {
                Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = stringResource(R.string.reader_back))
            }
            Text(
                title,
                Modifier.weight(1f).padding(horizontal = 4.dp),
                style = MaterialTheme.typography.titleMedium,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            if (onBookmark != null) {
                IconButton(onClick = onBookmark, modifier = Modifier.testTag(ReaderTags.BOOKMARK)) {
                    Icon(
                        if (bookmarked) ReaderIcons.Bookmark else ReaderIcons.BookmarkOutline,
                        contentDescription =
                            stringResource(if (bookmarked) R.string.reader_bookmark_remove else R.string.reader_bookmark_add),
                    )
                }
            }
            if (clips != null) ClipsMenu(clips, clipCount, page)
            if (hasContents) {
                IconButton(onClick = onContents, modifier = Modifier.testTag(ReaderTags.CONTENTS)) {
                    Icon(Icons.AutoMirrored.Filled.List, contentDescription = stringResource(R.string.reader_contents))
                }
            }
            IconButton(onClick = onSettings, modifier = Modifier.testTag(ReaderTags.SETTINGS)) {
                Icon(Icons.Filled.Settings, contentDescription = stringResource(R.string.reader_settings))
            }
        }
    }
}

@Composable
private fun ClipsMenu(
    clips: ReaderClips,
    count: Int,
    page: Int?,
) {
    var open by remember { mutableStateOf(false) }
    Box {
        IconButton(onClick = { open = true }, modifier = Modifier.testTag(ReaderTags.CLIPS)) {
            Icon(ReaderIcons.Clip, contentDescription = stringResource(R.string.reader_clippings))
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            val savePage = clips.savePage
            if (savePage != null && page != null) {
                DropdownMenuItem(
                    text = { Text(stringResource(R.string.reader_save_page)) },
                    onClick = {
                        open = false
                        savePage(page)
                    },
                    modifier = Modifier.testTag(ReaderTags.SAVE_PAGE),
                )
            }
            val saveRegion = clips.saveRegion
            if (saveRegion != null && page != null) {
                DropdownMenuItem(
                    text = { Text(stringResource(R.string.reader_save_region)) },
                    onClick = {
                        open = false
                        saveRegion(page)
                    },
                    modifier = Modifier.testTag(ReaderTags.SAVE_REGION),
                )
            }
            if (count > 0) {
                DropdownMenuItem(
                    text = { Text(pluralStringResource(R.plurals.reader_clippings_count, count, count)) },
                    onClick = {
                        open = false
                        clips.showList()
                    },
                    modifier = Modifier.testTag(ReaderTags.CLIP_LIST),
                )
            }
        }
    }
}

private const val PDF_GUARD_DIR = "pdfview"
private const val SPOT_ID = "clipping-spot"
private const val SPOT_SETTLE_MS = 400L
private const val SPOT_FLASH_MS = 3_000L

@Composable
internal fun BottomBar(
    session: ReaderSession,
    timeLeft: String? = null,
    onSearch: (() -> Unit)?,
    onMarks: (() -> Unit)?,
    onReadAloud: (() -> Unit)?,
    onListen: (() -> Unit)? = null,
) {
    var dragging by remember { mutableStateOf<Float?>(null) }
    val value = dragging ?: session.fraction
    val percent = (value * 100).toInt().coerceIn(0, 100)
    val label =
        session.pageLabel?.let { stringResource(R.string.reader_page_label, it) } ?: stringResource(R.string.reader_percent, percent)
    Surface(
        Modifier.fillMaxWidth().testTag(ReaderTags.BOTTOM_BAR),
        color = MaterialTheme.colorScheme.surface.copy(alpha = 0.96f),
        shadowElevation = 2.dp,
    ) {
        Column(Modifier.windowInsetsPadding(WindowInsets.navigationBars).padding(horizontal = 16.dp, vertical = 6.dp)) {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                Text(
                    session.chapter.orEmpty(),
                    Modifier.weight(1f),
                    style = MaterialTheme.typography.labelMedium,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(label, style = MaterialTheme.typography.labelMedium)
            }
            timeLeft?.let { Text(it, Modifier.align(Alignment.CenterHorizontally), style = MaterialTheme.typography.labelSmall) }
            val description = stringResource(R.string.reader_position)
            Slider(
                value = value,
                onValueChange = { dragging = it },
                onValueChangeFinished = {
                    dragging?.let {
                        session.jump()
                        session.commands?.goToFraction(it)
                    }
                    dragging = null
                },
                modifier = Modifier.testTag(ReaderTags.SLIDER).semantics { contentDescription = description },
            )
            if (session.jumpedFrom != null && session.jumpedFrom != session.position && session.visitedFrom == null) {
                TextButton(
                    onClick = { session.wayBack()?.let { session.commands?.goTo(it) } },
                    modifier = Modifier.align(Alignment.CenterHorizontally).testTag(ReaderTags.WAY_BACK),
                ) { Text(stringResource(R.string.reader_return_place)) }
            }
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceEvenly) {
                onSearch?.let {
                    IconButton(onClick = it, modifier = Modifier.testTag(ReaderTags.SEARCH)) {
                        Icon(Icons.Filled.Search, contentDescription = stringResource(R.string.reader_search))
                    }
                }
                onMarks?.let {
                    IconButton(onClick = it, modifier = Modifier.testTag(ReaderTags.MARKS)) {
                        Icon(ReaderIcons.Bookmark, contentDescription = stringResource(R.string.reader_marks))
                    }
                }
                onListen?.let {
                    IconButton(onClick = it, modifier = Modifier.testTag(VoiceTags.LISTEN)) {
                        Icon(ReaderIcons.Listen, contentDescription = stringResource(R.string.reader_voice_listen))
                    }
                }
                onReadAloud?.let {
                    IconButton(onClick = it, modifier = Modifier.testTag(ReaderTags.READ_ALOUD)) {
                        Icon(ReaderIcons.Speak, contentDescription = stringResource(R.string.reader_speak))
                    }
                }
            }
        }
    }
}

@Composable
private fun ContentsList(
    toc: List<TocEntry>,
    onPick: (TocEntry) -> Unit,
) {
    if (toc.isEmpty()) {
        Text(stringResource(R.string.reader_contents_empty), Modifier.padding(24.dp))
        return
    }
    val flat = remember(toc) { flatten(toc, 0) }
    LazyColumn(Modifier.fillMaxWidth()) {
        items(flat) { (entry, depth) ->
            Text(
                entry.label,
                Modifier
                    .fillMaxWidth()
                    .clickable {
                        onPick(
                            entry,
                        )
                    }.padding(start = (20 + depth * 16).dp, end = 20.dp, top = 12.dp, bottom = 12.dp),
                style = MaterialTheme.typography.bodyLarge,
            )
        }
    }
}

private fun flatten(
    entries: List<TocEntry>,
    depth: Int,
): List<Pair<TocEntry, Int>> = entries.flatMap { listOf(it to depth) + flatten(it.children, depth + 1) }

@Composable
private fun ErrorState(
    error: ReaderError,
    onExit: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Column(
        modifier.padding(32.dp).testTag(ReaderTags.ERROR),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text(
            stringResource(R.string.reader_error_title),
            style = MaterialTheme.typography.titleMedium,
            color = MaterialTheme.colorScheme.onBackground,
        )
        Text(
            when (error) {
                is ReaderError.Message -> error.text
                is ReaderError.Resource -> stringResource(error.id, *error.args.toTypedArray())
                ReaderError.WebViewTooOld -> stringResource(R.string.reader_error_webview)
            },
            color = MaterialTheme.colorScheme.onBackground,
        )
        Button(onClick = onExit) { Text(stringResource(R.string.reader_back)) }
    }
}

/** Only web pages leave the reader, and only after the user confirmed the link. */
private fun openInBrowser(
    context: android.content.Context,
    url: String,
) {
    val uri = url.toUri()
    if (uri.scheme != "http" && uri.scheme != "https") return
    try {
        context.startActivity(Intent(Intent.ACTION_VIEW, uri).addCategory(Intent.CATEGORY_BROWSABLE))
    } catch (_: ActivityNotFoundException) {
        // no browser installed: nothing to open
    }
}
