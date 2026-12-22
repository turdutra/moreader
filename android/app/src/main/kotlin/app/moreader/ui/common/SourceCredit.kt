package app.moreader.ui.common

import android.widget.Toast
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import app.moreader.R
import app.moreader.data.model.MetadataSource

const val SOURCE_CREDIT_TAG = "source-credit"

/** "From AniList" under a description; a tap opens the page in the browser (ADR 0029). */
@Composable
fun SourceCredit(
    source: MetadataSource,
    modifier: Modifier = Modifier,
) {
    val uriHandler = LocalUriHandler.current
    val context = LocalContext.current
    val noBrowser = stringResource(R.string.detail_no_browser)
    TextButton(
        onClick = {
            try {
                uriHandler.openUri(source.url)
            } catch (_: IllegalArgumentException) {
                Toast.makeText(context, noBrowser, Toast.LENGTH_LONG).show()
            }
        },
        modifier = modifier.testTag(SOURCE_CREDIT_TAG),
    ) {
        Text(stringResource(R.string.from_source, source.name))
    }
}
