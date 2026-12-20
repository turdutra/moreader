package app.moreader.feature.reader

import android.content.ActivityNotFoundException
import android.content.Intent
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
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
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.List
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalLifecycleOwner
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.core.net.toUri
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import app.moreader.feature.reader.locator.BookPosition
import app.moreader.feature.reader.prefs.ReaderPrefs
import app.moreader.feature.reader.readium.ReadiumBook
import app.moreader.feature.reader.readium.ReadiumReaderHost
import app.moreader.feature.reader.web.FoliateReaderHost
import app.moreader.feature.reader.web.TocEntry
import org.readium.r2.shared.util.Try
import java.io.File

/** A book on the device, ready to open. The app downloads it with its own HTTP client. */
class ReaderBook(
    val file: File,
    val format: BookFormat,
    val title: String,
    /** The file's name on the server (`story.fb2.zip`): a zipped FB2 is only recognised by it. */
    val sourceName: String = format.fileName,
)

/** The position another device saved after ours, offered to the reader ("jump to it?"). */
data class NewerPosition(
    val position: BookPosition,
    /** The device that wrote it, when the server still knows it. */
    val deviceName: String?,
)

object ReaderTags {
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
}

/**
 * The ebook reader screen: EPUB and PDF through Readium, MOBI/AZW3/FB2 through foliate-js (ADR 0013),
 * with one set of bars, table of contents, settings and progress bar for all of them.
 *
 * It knows nothing about the server. [onPosition] gets every new position (the app debounces and
 * saves it), [onFlush] is called when the screen pauses or closes so the last one is not lost, and
 * [newer] is a position another device saved while this one was open.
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
) {
    val systemDark = isSystemInDarkTheme()
    val colors = ReaderPalette.of(prefs.theme, systemDark)
    val session = remember(book) { ReaderSession(book.format, book.title) }
    var showContents by remember { mutableStateOf(false) }
    var showSettings by remember { mutableStateOf(false) }
    val context = LocalContext.current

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
            else -> onExit()
        }
    }
    SystemBarsEffect(hidden = !session.chromeVisible && !showSettings && !showContents, keepScreenOn = prefs.keepScreenOn)

    MaterialTheme(colorScheme = chromeColorScheme(colors)) {
        Box(modifier.fillMaxSize().background(Color(colors.background)).testTag(ReaderTags.ROOT)) {
            when (book.format.engine) {
                ReaderEngine.Readium -> ReadiumBookHost(book, start, prefs, session, onPosition)
                ReaderEngine.Foliate -> FoliateReaderHost(book.file, book.format, book.sourceName, start, prefs, session, onPosition)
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
            session.error?.let { error -> ErrorState(error, onExit, Modifier.align(Alignment.Center)) }

            AnimatedVisibility(
                visible = session.chromeVisible || session.error != null,
                modifier = Modifier.align(Alignment.TopCenter),
                enter = fadeIn(),
                exit = fadeOut(),
            ) {
                TopBar(
                    title = session.title,
                    hasContents = session.toc.isNotEmpty() || session.loading,
                    onBack = onExit,
                    onContents = { showContents = true },
                    onSettings = { showSettings = true },
                )
            }
            AnimatedVisibility(
                visible = session.chromeVisible && session.error == null,
                modifier = Modifier.align(Alignment.BottomCenter),
                enter = fadeIn(),
                exit = fadeOut(),
            ) {
                BottomBar(session)
            }
        }

        if (showContents) {
            ModalBottomSheet(onDismissRequest = { showContents = false }) {
                ContentsList(session.toc) { entry ->
                    session.commands?.goTo(entry)
                    showContents = false
                    session.chromeVisible = false
                }
            }
        }
        if (showSettings) {
            ModalBottomSheet(onDismissRequest = { showSettings = false }, modifier = Modifier.testTag(ReaderSettingsTags.SHEET)) {
                ReaderSettingsContent(prefs, book.format, session.fixedLayout, onPrefsChange)
            }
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
        newer?.let { offer ->
            val percent = offer.position.percent.toInt()
            AlertDialog(
                modifier = Modifier.testTag(ReaderTags.NEWER_DIALOG),
                onDismissRequest = { onNewerAnswer(false) },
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

/** Opens the book with Readium (off the main thread), then hands the publication to its host. */
@Composable
private fun ReadiumBookHost(
    book: ReaderBook,
    start: BookPosition?,
    prefs: ReaderPrefs,
    session: ReaderSession,
    onPosition: (BookPosition) -> Unit,
) {
    val context = LocalContext.current
    val opened by produceState<ReadiumBook?>(null, book) {
        when (val result = ReadiumBook.open(context, book.file, book.format)) {
            is Try.Success -> {
                value = result.value
            }

            is Try.Failure -> {
                session.loading = false
                session.error = ReaderError.Message(result.value.message)
            }
        }
    }
    val readiumBook = opened
    DisposableEffect(readiumBook) { onDispose { readiumBook?.close() } }
    if (readiumBook != null) {
        ReadiumReaderHost(readiumBook, start, prefs, session, onPosition)
    }
}

@Composable
private fun TopBar(
    title: String,
    hasContents: Boolean,
    onBack: () -> Unit,
    onContents: () -> Unit,
    onSettings: () -> Unit,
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
private fun BottomBar(session: ReaderSession) {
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
            val description = stringResource(R.string.reader_position)
            Slider(
                value = value,
                onValueChange = { dragging = it },
                onValueChangeFinished = {
                    dragging?.let { session.commands?.goToFraction(it) }
                    dragging = null
                },
                modifier = Modifier.testTag(ReaderTags.SLIDER).semantics { contentDescription = description },
            )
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
