package app.moreader.ui.common

import androidx.compose.runtime.Composable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.ui.res.stringResource
import app.moreader.R
import app.moreader.data.library.EBOOK_KINDS
import app.moreader.data.model.ItemKind
import app.moreader.data.repo.toLoadError
import app.moreader.data.sync.FolderException

/** The server has shelves and one filter (ADR 0036): false keeps the screens of an older one. */
val LocalShelved = compositionLocalOf { false }

/** A tap on a shelf, genre or tag of a book: the Library, filtered by it. */
sealed interface LibraryTap {
    data class Shelf(
        val id: Long,
    ) : LibraryTap

    data class Genre(
        val slug: String,
    ) : LibraryTap

    data class Tag(
        val tag: String,
    ) : LibraryTap
}

val LocalLibraryTap = compositionLocalOf<((LibraryTap) -> Unit)?> { null }

/**
 * A format as a card says it: with shelves EPUB, PDF, MOBI and FB2 are all "Ebook". Where a file is chosen
 * ([label]) the exact format is named.
 */
@Composable
fun ItemKind.cardLabel(): String = if (LocalShelved.current && this in EBOOK_KINDS) stringResource(R.string.kind_ebook) else label()

/** "Ebook · Audiobook", each once. */
@Composable
fun formatsLine(kinds: List<ItemKind>): String = kinds.map { it.cardLabel() }.distinct().joinToString(" · ")

/** Why a change of a shelf could not be made, in the words of shelves (a shelf is a folder underneath). */
@Composable
fun shelfProblemText(problem: Throwable): String =
    if (problem is FolderException) {
        when (problem.textRes) {
            R.string.folder_refused_gone -> stringResource(R.string.shelf_gone)
            R.string.folder_refused_name -> stringResource(R.string.shelf_name)
            else -> stringResource(problem.textRes, *problem.args.toTypedArray())
        }
    } else {
        problem.toLoadError().message()
    }
