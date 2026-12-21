package app.moreader.ui.comic

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.moreader.R
import app.moreader.feature.comic.ComicBookmarks
import app.moreader.feature.comic.ComicClips
import app.moreader.feature.comic.ComicReader
import app.moreader.feature.comic.rememberPageReporter
import app.moreader.ui.common.CenteredProgress
import app.moreader.ui.common.MessageState
import app.moreader.ui.common.message
import app.moreader.ui.common.volumeChapterLabel
import coil3.ImageLoader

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
            val reporter = rememberPageReporter { page, pages -> viewModel.onPage(page, pages) }
            val next = comic.next
            val marked by viewModel.bookmarks.collectAsStateWithLifecycle(emptyList())
            val bookmarks =
                if (viewModel.hasBookmarks) {
                    ComicBookmarks(marked.map { it.page }.distinct().sorted(), viewModel::toggleBookmark)
                } else {
                    null
                }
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
            )
        }
    }
}
