package app.moreader.feature.comic

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Star
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp

/**
 * The bookmarks of the open comic, kept by the app (it stores them offline and syncs them, ADR 0014/0015); the reader
 * only shows them and asks for changes. Pass null to [ComicReader] for a comic that cannot have bookmarks.
 */
data class ComicBookmarks(
    /** The bookmarked pages, 1-based, in page order. */
    val pages: List<Int>,
    /** The reader asks to add a bookmark on [page] (1-based) of [pageCount] pages, or to remove the one there. */
    val onToggle: (page: Int, pageCount: Int) -> Unit,
)

internal const val TAG_BOOKMARKS = "comic-bookmarks-panel"

/** The list of bookmarked pages as a card over the bottom of the page; tapping one goes there. */
@Composable
internal fun BookmarksPanel(
    pages: List<Int>,
    palette: ComicPalette,
    onGo: (page: Int) -> Unit,
    onRemove: (page: Int) -> Unit,
    onClose: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Surface(
        modifier.testTag(TAG_BOOKMARKS).fillMaxWidth().padding(horizontal = 12.dp, vertical = 8.dp),
        shape = RoundedCornerShape(12.dp),
        color = palette.chrome.copy(alpha = 0.98f),
        contentColor = palette.onBackground,
        shadowElevation = 4.dp,
    ) {
        Column(Modifier.padding(vertical = 8.dp)) {
            Row(Modifier.padding(start = 16.dp, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(
                    stringResource(R.string.comic_bookmarks),
                    Modifier.weight(1f),
                    style = MaterialTheme.typography.titleSmall,
                )
                IconButton(onClick = onClose) {
                    Icon(Icons.Filled.Close, contentDescription = stringResource(R.string.comic_close))
                }
            }
            if (pages.isEmpty()) {
                Text(
                    stringResource(R.string.comic_bookmarks_empty),
                    Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
                    style = MaterialTheme.typography.bodyMedium,
                )
            } else {
                LazyColumn(Modifier.heightIn(max = 240.dp).windowInsetsPadding(WindowInsets.navigationBars)) {
                    items(pages, key = { it }) { page ->
                        Row(
                            Modifier.fillMaxWidth().clickable { onGo(page) }.padding(start = 16.dp, end = 4.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            Icon(Icons.Filled.Star, contentDescription = null, tint = palette.accent)
                            Text(stringResource(R.string.comic_bookmark_page, page), Modifier.weight(1f))
                            IconButton(onClick = { onRemove(page) }) {
                                Icon(Icons.Filled.Delete, contentDescription = stringResource(R.string.comic_bookmark_remove, page))
                            }
                        }
                    }
                }
            }
        }
    }
}
