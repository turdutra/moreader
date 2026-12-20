package app.moreader.feature.comic

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp

/** After the last page: the card that goes on to the next volume or chapter. */
@Composable
internal fun EndCard(
    nextLabel: String,
    onNext: () -> Unit,
    palette: ComicPalette,
    modifier: Modifier = Modifier,
) {
    Column(
        modifier.testTag(TAG_END_CARD).padding(32.dp),
        verticalArrangement = Arrangement.spacedBy(20.dp, Alignment.CenterVertically),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(
            stringResource(R.string.comic_end_title),
            style = MaterialTheme.typography.titleLarge,
            color = palette.onBackground,
            textAlign = TextAlign.Center,
            modifier = Modifier.semantics { heading() },
        )
        Button(
            onClick = onNext,
            colors = ButtonDefaults.buttonColors(containerColor = palette.accent, contentColor = palette.onAccent),
        ) {
            Text(stringResource(R.string.comic_next_card, nextLabel))
        }
    }
}

/** The end card as a full-size pager page. */
@Composable
internal fun EndCardPage(nextLabel: String, onNext: () -> Unit, palette: ComicPalette) {
    EndCard(nextLabel, onNext, palette, Modifier.fillMaxSize())
}
