package app.moreader.ui.reader

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.moreader.R
import app.moreader.feature.reader.BookReader
import app.moreader.feature.reader.OwnFonts
import app.moreader.feature.reader.ReaderBook
import app.moreader.feature.reader.SelectionLookup
import app.moreader.feature.reader.marks.ReaderClips
import app.moreader.feature.reader.marks.ReaderNotes
import app.moreader.feature.reader.speech.ReadAloud
import app.moreader.ui.common.MessageState
import app.moreader.ui.common.ReadingClock
import app.moreader.ui.common.message
import app.moreader.ui.common.timeLeftText
import kotlinx.serialization.json.JsonObject

object ReaderScreenTags {
    const val LOADING = "reader-loading"
}

/** Downloads the book, then shows the reader. Back (or the reader's own back button) calls [onExit]. */
@Composable
fun ReaderScreen(
    viewModel: ReaderViewModel,
    onExit: () -> Unit,
    modifier: Modifier = Modifier,
    notes: ReaderNotes? = null,
    lookup: SelectionLookup? = null,
    readAloud: ReadAloud? = null,
    clips: ReaderClips? = null,
    /** The locator of the clipping the book was opened at: marked for a moment. */
    spot: JsonObject? = null,
    ownFonts: OwnFonts? = null,
    /** The reader got over a failure: for the crash reports. */
    onProblem: (Throwable) -> Unit = {},
) {
    val load by viewModel.load.collectAsStateWithLifecycle()
    val prefs by viewModel.prefs.collectAsStateWithLifecycle()
    val newer by viewModel.newer.collectAsStateWithLifecycle()
    val returnTo by viewModel.returnTo.collectAsStateWithLifecycle()
    val looking by viewModel.looking.collectAsStateWithLifecycle()
    val onlyThisBook by viewModel.onlyThisBook.collectAsStateWithLifecycle()
    val inStep by viewModel.inStepQuestion.collectAsStateWithLifecycle()
    when (val state = load) {
        is ReaderLoad.Loading -> {
            Column(
                modifier.fillMaxSize().padding(32.dp).testTag(ReaderScreenTags.LOADING),
                verticalArrangement = Arrangement.spacedBy(16.dp, Alignment.CenterVertically),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                if (state.fraction != null) {
                    LinearProgressIndicator(progress = { state.fraction })
                } else {
                    CircularProgressIndicator()
                }
                Text(viewModel.title, style = MaterialTheme.typography.titleMedium)
                Text(stringResource(R.string.reader_preparing), style = MaterialTheme.typography.bodyMedium)
            }
        }

        is ReaderLoad.Failed -> {
            MessageState(
                title = stringResource(R.string.reader_open_failed),
                body = if (state.noFile) stringResource(R.string.reader_no_file) else state.error.message(),
                actionLabel = stringResource(R.string.retry),
                onAction = viewModel::retry,
                modifier = modifier,
            )
        }

        is ReaderLoad.Ready -> {
            val start = remember(state) { viewModel.resumeAt(state.start) }
            val left by viewModel.timeLeft.collectAsStateWithLifecycle()
            ReadingClock(onHidden = viewModel::readingHidden, onShown = viewModel::readingShown)
            BookReader(
                onProblem = onProblem,
                book = ReaderBook(state.book.file, state.book.format, viewModel.title, state.book.sourceName, state.book.arriving),
                start = start,
                onUserTurn = viewModel::userTurned,
                returnTo = returnTo,
                onReturn = viewModel::endVisit,
                onReadAloud = viewModel::readHere,
                prefs = prefs,
                onPrefsChange = { next -> viewModel.updatePrefs { next } },
                onPosition = viewModel::onPosition,
                onFlush = viewModel::flush,
                onExit = onExit,
                modifier = modifier,
                newer = newer,
                onNewerAnswer = viewModel::answerNewer,
                onNewerDismiss = viewModel::dismissNewer,
                notes = notes,
                lookup = lookup,
                readAloud = readAloud,
                clips = clips,
                spot = spot,
                ownFonts = ownFonts,
                onlyThisBook = onlyThisBook,
                onOnlyThisBook = viewModel::setOnlyThisBook,
                onKeepPlace = if (looking) viewModel::keepPlace else null,
                onPage = viewModel::onPage,
                timeLeft = timeLeftText(left),
                inStep = inStep,
                onInStepAnswer = viewModel::answerInStep,
                onInStepDismiss = viewModel::dismissInStep,
                voice = viewModel.voice,
            )
        }
    }
}
