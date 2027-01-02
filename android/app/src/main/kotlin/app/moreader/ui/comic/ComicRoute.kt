package app.moreader.ui.comic

import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.moreader.R
import app.moreader.feature.comic.ComicBookmarks
import app.moreader.feature.comic.ComicClips
import app.moreader.feature.comic.ComicHiding
import app.moreader.feature.comic.ComicReader
import app.moreader.feature.comic.ComicReading
import app.moreader.feature.comic.ComicWindow
import app.moreader.feature.comic.LocalComicHiding
import app.moreader.feature.comic.LocalComicReading
import app.moreader.feature.comic.rememberPageReporter
import app.moreader.ui.common.CenteredProgress
import app.moreader.ui.common.MessageState
import app.moreader.ui.common.ReadingClock
import app.moreader.ui.common.message
import app.moreader.ui.common.timeLeftText
import app.moreader.ui.common.volumeChapterLabel
import coil3.ImageLoader
import app.moreader.feature.reader.R as ReaderR

/** The comic reader of the app: wires [ComicViewModel] to the `:feature:comic` module. */
@Composable
fun ComicRoute(
    viewModel: ComicViewModel,
    imageLoader: ImageLoader,
    onExit: () -> Unit,
    onOpenNext: (NextVolume) -> Unit,
    modifier: Modifier = Modifier,
    /** Saving pages and regions of this comic; null offers none. */
    clips: ComicClips? = null,
) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    val size = LocalWindowInfo.current.containerSize
    val density = LocalDensity.current.density
    // Set before the comic is there: it is what the next volume is made ready for.
    SideEffect { if (size.width > 0) viewModel.window = ComicWindow(size.width / density, size.height / density, density) }
    when (val current = state) {
        ComicLoadState.Loading -> {
            CenteredProgress()
        }

        is ComicLoadState.Failed -> {
            MessageState(
                title = stringResource(R.string.comic_open_failed),
                body = current.error.message(),
                actionLabel = stringResource(R.string.retry),
                onAction = viewModel::load,
            )
        }

        is ComicLoadState.Ready -> {
            val comic = current.comic
            val offer by viewModel.newer.collectAsStateWithLifecycle()
            offer?.let { NewerPageDialog(it, viewModel::answerNewer, viewModel::dismissNewer) }
            val hiding by viewModel.hiding.collectAsStateWithLifecycle()
            hiding?.let { HidingDialog(it, viewModel::setHidden, viewModel::dismissHiding) }
            val next = comic.next
            val marked by viewModel.bookmarks.collectAsStateWithLifecycle(emptyList())
            val bookmarks =
                if (viewModel.hasBookmarks) {
                    ComicBookmarks(marked.map { it.page }.distinct().sorted(), viewModel::toggleBookmark)
                } else {
                    null
                }
            key(comic.jumps) {
                val reporter =
                    rememberPageReporter(onLeave = viewModel::leave) { page, pages -> viewModel.onPage(page, pages) }
                val left by viewModel.timeLeft.collectAsStateWithLifecycle()
                val showTimeLeft by viewModel.showTimeLeft.collectAsStateWithLifecycle()
                val timeLeft = timeLeftText(left)
                ReadingClock(onHidden = viewModel::readingHidden, onShown = viewModel::readingShown)
                val reading = ComicReading(viewModel::onScreen, timeLeft, showTimeLeft, viewModel::setShowTimeLeft)
                val mayHide by viewModel.mayHide.collectAsStateWithLifecycle()
                val pages =
                    ComicHiding(
                        onPages = viewModel::onPages,
                        onHide = if (mayHide) viewModel::askToHide else null,
                        onShow = if (mayHide) { page -> viewModel.setHidden(page, false) } else null,
                        asked = viewModel.visitedPage,
                    )
                CompositionLocalProvider(LocalComicReading provides reading, LocalComicHiding provides pages) {
                    ComicReader(
                        source = comic.source,
                        settings = comic.settings,
                        startPage = comic.startPage,
                        onPageChanged = reporter::report,
                        onSettingsChanged = viewModel::onSettingsChanged,
                        onExit = onExit,
                        nextLabel = next?.let { volumeChapterLabel(it.volumeNumber, it.chapterNumber) ?: it.title },
                        onNext = next?.let { { onOpenNext(it) } },
                        imageLoader = imageLoader,
                        modifier = modifier,
                        title = comic.title,
                        bookmarks = bookmarks,
                        clips = clips,
                        onPageShown = viewModel::onPageShown,
                        onUseForAll = viewModel::useForAll,
                    )
                }
            }
        }
    }
}

/** "Hide this page?", with in how many comics it is; after it, a way to take it back. */
@Composable
private fun HidingDialog(
    hiding: Hiding,
    onSet: (page: Int, hide: Boolean) -> Unit,
    onDismiss: () -> Unit,
) {
    when (hiding) {
        is Hiding.Ask -> {
            val change = hiding.change
            val more =
                when {
                    change.pageOnly -> stringResource(R.string.hide_page_only)
                    !change.exact -> stringResource(R.string.hide_page_more)
                    else -> null
                }
            AlertDialog(
                onDismissRequest = onDismiss,
                title = { Text(stringResource(R.string.hide_page_question)) },
                text = {
                    val count = pluralStringResource(R.plurals.hide_page_in, change.comics, change.comics)
                    Text(listOfNotNull(count, more).joinToString("\n\n"))
                },
                confirmButton = {
                    TextButton(onClick = { onSet(hiding.page, true) }) { Text(stringResource(R.string.hide_page_confirm)) }
                },
                dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.cancel)) } },
            )
        }

        is Hiding.Done -> {
            AlertDialog(
                onDismissRequest = onDismiss,
                text = { Text(stringResource(R.string.page_hidden)) },
                confirmButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.hide_page_ok)) } },
                dismissButton = {
                    TextButton(onClick = { onSet(hiding.page, false) }) { Text(stringResource(R.string.hide_page_undo)) }
                },
            )
        }

        is Hiding.Failed -> {
            AlertDialog(
                onDismissRequest = onDismiss,
                text = { Text(hiding.error.message()) },
                confirmButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.hide_page_ok)) } },
            )
        }
    }
}

/** The same question as the ebook reader's: another device saved a later place. */
@Composable
private fun NewerPageDialog(
    offer: NewerPage,
    onAnswer: (Boolean) -> Unit,
    onDismiss: () -> Unit,
) {
    val percent = offer.percent.toInt()
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(ReaderR.string.reader_newer_title)) },
        text = {
            Text(
                if (offer.deviceName != null) {
                    stringResource(ReaderR.string.reader_newer_body, offer.deviceName, percent)
                } else {
                    stringResource(ReaderR.string.reader_newer_body_unknown_device, percent)
                },
            )
        },
        confirmButton = { TextButton(onClick = { onAnswer(true) }) { Text(stringResource(ReaderR.string.reader_newer_jump)) } },
        dismissButton = { TextButton(onClick = { onAnswer(false) }) { Text(stringResource(ReaderR.string.reader_newer_keep)) } },
    )
}
