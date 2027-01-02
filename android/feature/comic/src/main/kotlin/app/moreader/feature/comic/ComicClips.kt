package app.moreader.feature.comic

import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.foundation.layout.Box
import androidx.compose.ui.unit.dp

/** A rectangle to draw on a page, as fractions of it: where a clipping was taken. [page] is the server's page index. */
data class PageOutline(
    val page: Int,
    val x: Float,
    val y: Float,
    val width: Float,
    val height: Float,
)

/**
 * Keeping pages of the open comic as clippings (ADR 0023); the app stores them and draws the crop frame, the reader
 * only offers it. Pages are the server's page indexes, 0 for the first. Pass null to [ComicReader] to offer none.
 */
data class ComicClips(
    /** How many clippings the book has. */
    val count: Int,
    val onSavePage: (page: Int) -> Unit,
    /** "Save region…", also a long press on a page. */
    val onSaveRegion: (page: Int) -> Unit,
    /** "N clippings in this book". */
    val onShowList: () -> Unit,
    /** The region the reader was opened at. */
    val outline: PageOutline? = null,
    /** Visiting a clipping: the page (1-based) the user is really on, offered as "Back to where I was". */
    val returnPage: Int? = null,
    /** Ends the visit; the reader then goes back to [returnPage]. */
    val onReturn: () -> Unit = {},
)

internal const val TAG_CLIP_BUTTON = "comic-clip"
internal const val TAG_CLIP_PAGE = "comic-clip-page"
internal const val TAG_CLIP_REGION = "comic-clip-region"
internal const val TAG_CLIP_LIST = "comic-clip-list"
internal const val TAG_HIDE_PAGE = "comic-hide-page"
internal const val TAG_RETURN = "comic-return"

private val Scissors: ImageVector =
    ImageVector
        .Builder("Clip", 24.dp, 24.dp, 24f, 24f)
        .addPath(
            addPathNodes(
                "M9.64,7.64c0.23,-0.5 0.36,-1.05 0.36,-1.64 0,-2.21 -1.79,-4 -4,-4S2,3.79 2,6s1.79,4 4,4c0.59,0 1.14,-0.13 " +
                    "1.64,-0.36L10,12l-2.36,2.36C7.14,14.13 6.59,14 6,14c-2.21,0 -4,1.79 -4,4s1.79,4 4,4 4,-1.79 4,-4c0,-0.59 " +
                    "-0.13,-1.14 -0.36,-1.64L12,14l7,7h3v-1L9.64,7.64zM6,8c-1.1,0 -2,-0.89 -2,-2s0.9,-2 2,-2 2,0.89 2,2 -0.9,2 " +
                    "-2,2zM6,20c-1.1,0 -2,-0.89 -2,-2s0.9,-2 2,-2 2,0.89 2,2 -0.9,2 -2,2zM12,12.5c-0.28,0 -0.5,-0.22 -0.5,-0.5s0.22," +
                    "-0.5 0.5,-0.5 0.5,0.22 0.5,0.5 -0.22,0.5 -0.5,0.5zM19,3l-6,6 2,2 7,-7V3h-3z",
            ),
            fill = SolidColor(Color.Black),
        ).build()

/** The top bar's clipping button and its menu, which also hides the page (ADR 0039 slice 13). */
@Composable
internal fun ClipButton(
    clips: ComicClips?,
    info: PageInfo,
    hiding: ComicHiding,
) {
    val page = info.index
    // Never the cover.
    val hide = if (info.hidden) hiding.onShow else hiding.onHide
    val mayHide = hide != null && page > 0
    if (clips == null && !mayHide) return
    var open by remember { mutableStateOf(false) }
    Box {
        IconButton(onClick = { open = true }, modifier = Modifier.testTag(TAG_CLIP_BUTTON)) {
            Icon(Scissors, contentDescription = stringResource(R.string.comic_clip))
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            if (mayHide) {
                DropdownMenuItem(
                    text = {
                        Text(stringResource(if (info.hidden) R.string.comic_show_page_again else R.string.comic_hide_page))
                    },
                    onClick = {
                        open = false
                        hide?.invoke(page)
                    },
                    modifier = Modifier.testTag(TAG_HIDE_PAGE),
                )
            }
            if (clips == null) return@DropdownMenu
            DropdownMenuItem(
                text = { Text(stringResource(R.string.comic_save_page)) },
                onClick = {
                    open = false
                    clips.onSavePage(page)
                },
                modifier = Modifier.testTag(TAG_CLIP_PAGE),
            )
            DropdownMenuItem(
                text = { Text(stringResource(R.string.comic_save_region)) },
                onClick = {
                    open = false
                    clips.onSaveRegion(page)
                },
                modifier = Modifier.testTag(TAG_CLIP_REGION),
            )
            if (clips.count > 0) {
                DropdownMenuItem(
                    text = { Text(pluralStringResource(R.plurals.comic_clippings_count, clips.count, clips.count)) },
                    onClick = {
                        open = false
                        clips.onShowList()
                    },
                    modifier = Modifier.testTag(TAG_CLIP_LIST),
                )
            }
        }
    }
}
