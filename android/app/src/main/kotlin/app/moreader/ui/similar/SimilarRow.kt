package app.moreader.ui.similar

import android.widget.Toast
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.data.repo.SimilarBook
import app.moreader.ui.common.CoverAspect
import app.moreader.ui.common.CoverImage

object SimilarTags {
    const val ROW = "similar-row"
    const val SHEET = "similar-sheet"
    const val SEE = "similar-see"

    fun book(book: SimilarBook) =
        if (book.workId != null) "similar-work-${book.workId}" else "similar-external-${book.provider}-${book.externalId}"
}

/**
 * A row of small covers that scrolls sideways (ADR 0027). Nothing at all without books. A library book opens through
 * [onOpenBook]; one outside the library opens a sheet here.
 */
@Composable
fun SimilarRow(
    title: String,
    books: List<SimilarBook>,
    onOpenBook: (workId: Long) -> Unit,
    modifier: Modifier = Modifier,
) {
    if (books.isEmpty()) return
    var sheet by rememberSaveable { mutableStateOf<String?>(null) }
    Column(modifier.fillMaxWidth().testTag(SimilarTags.ROW), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(title, style = MaterialTheme.typography.titleMedium, modifier = Modifier.semantics { heading() })
        // Not lazy (20 books at most): the row keeps one height while it scrolls, so nothing below it jumps.
        Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            books.forEach { book ->
                Tile(book) { if (book.workId != null) onOpenBook(book.workId) else sheet = book.externalKey }
            }
        }
    }
    books.firstOrNull { it.externalId != null && it.externalKey == sheet }?.let { ExternalSheet(it) { sheet = null } }
}

/** Ids of two providers may be the same number. */
private val SimilarBook.externalKey get() = "$provider/$externalId"

@Composable
private fun Tile(
    book: SimilarBook,
    onClick: () -> Unit,
) {
    Column(
        Modifier.width(112.dp).clickable(role = Role.Button, onClick = onClick).testTag(SimilarTags.book(book)),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        // The title below says which book this is: TalkBack does not need it twice.
        CoverImage(book.coverUrl, book.title, Modifier.width(112.dp).aspectRatio(CoverAspect).clearAndSetSemantics { })
        Text(book.title, style = MaterialTheme.typography.bodyMedium, maxLines = 2, overflow = TextOverflow.Ellipsis)
        if (book.externalId != null) {
            Text(
                stringResource(R.string.not_in_library),
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.primary,
            )
        }
        book.because?.let {
            Text(
                stringResource(R.string.because_you_liked, it),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 3,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun ExternalSheet(
    book: SimilarBook,
    onDismiss: () -> Unit,
) {
    val uriHandler = LocalUriHandler.current
    val context = LocalContext.current
    val noBrowser = stringResource(R.string.detail_no_browser)
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)) {
        Column(
            Modifier
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .padding(start = 24.dp, end = 24.dp, bottom = 24.dp)
                .testTag(SimilarTags.SHEET),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            CoverImage(book.coverUrl, book.title, Modifier.width(140.dp).aspectRatio(CoverAspect))
            Text(book.title, style = MaterialTheme.typography.titleLarge, modifier = Modifier.semantics { heading() })
            if (book.authors.isNotEmpty()) Text(book.authors.joinToString(", "))
            book.year?.let { Text(it.toString(), color = MaterialTheme.colorScheme.onSurfaceVariant) }
            Text(stringResource(R.string.not_in_library), color = MaterialTheme.colorScheme.primary)
            book.description?.let { Text(it, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.fillMaxWidth()) }
            book.url?.let { url ->
                Button(
                    onClick = {
                        try {
                            uriHandler.openUri(url)
                        } catch (_: IllegalArgumentException) {
                            Toast.makeText(context, noBrowser, Toast.LENGTH_LONG).show()
                        }
                    },
                    modifier = Modifier.testTag(SimilarTags.SEE),
                ) {
                    Text(stringResource(if (book.provider == "anilist") R.string.see_on_anilist else R.string.see_on_hardcover))
                }
            }
        }
    }
}
