package app.moreader.ui.library

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.width
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.data.library.LibrarySort
import app.moreader.data.library.SeriesSort
import app.moreader.data.library.SeriesSortKey
import app.moreader.data.library.SortKey

object SortTags {
    const val BUTTON = "library-sort"
    const val USE_AS_DEFAULT = "sort-use-as-default"

    fun choice(wire: String) = "sort-$wire"
}

@Composable
fun sortName(key: SortKey): String =
    stringResource(
        when (key) {
            SortKey.Title -> R.string.sort_title
            SortKey.Author -> R.string.sort_author
            SortKey.Added -> R.string.sort_added
            SortKey.LastRead -> R.string.sort_last_read
            SortKey.Published -> R.string.sort_published
            SortKey.Series -> R.string.sort_series
            SortKey.Rating -> R.string.sort_rating
            SortKey.Shelf -> R.string.sort_my_order
        },
    )

@Composable
private fun seriesSortName(key: SeriesSortKey): String =
    stringResource(
        when (key) {
            SeriesSortKey.Name -> R.string.sort_name
            SeriesSortKey.Added -> R.string.sort_added
            SeriesSortKey.LastRead -> R.string.sort_last_read
        },
    )

/** "Title ↑": the order in words, with its direction. */
@Composable
fun sortLabel(sort: LibrarySort): String =
    if (sort.key == SortKey.Shelf) sortName(sort.key) else sortName(sort.key) + " " + arrow(sort.descending)

private fun arrow(descending: Boolean) = if (descending) "↓" else "↑"

/** The sorts of the Books view; an older server is offered only those it has, and cannot keep a default. */
@Composable
fun SortButton(
    sort: LibrarySort,
    newServer: Boolean,
    onChoose: (SortKey) -> Unit,
    onUseAsDefault: () -> Unit,
    /** The filter is one reading list: its own order is offered too (ADR 0036). */
    myOrder: Boolean = false,
    /** The button says the order in words beside its icon (the line above the list, ADR 0036). */
    words: Boolean = false,
) {
    val choices = SortKey.entries.filter { if (it == SortKey.Shelf) myOrder else newServer || it.old }
    // Only a turned-around order has an arrow: "Recently added" says enough.
    val label =
        if (!words) {
            null
        } else if (sort.reversed) {
            sortLabel(sort)
        } else {
            sortName(sort.key)
        }
    Menu(label) { close ->
        choices.forEach { key ->
            Choice(sortName(key), key == sort.key, sort.descending.takeIf { key != SortKey.Shelf }, SortTags.choice(key.wire)) {
                close()
                onChoose(key)
            }
        }
        if (newServer && sort.key != SortKey.Shelf) {
            HorizontalDivider()
            DropdownMenuItem(
                text = { Text(stringResource(R.string.sort_use_as_default)) },
                onClick = {
                    close()
                    onUseAsDefault()
                },
                modifier = Modifier.testTag(SortTags.USE_AS_DEFAULT),
            )
        }
    }
}

/** The sorts of the Series view. */
@Composable
fun SeriesSortButton(
    sort: SeriesSort,
    onChoose: (SeriesSortKey) -> Unit,
) {
    Menu { close ->
        SeriesSortKey.entries.forEach { key ->
            Choice(seriesSortName(key), key == sort.key, sort.descending, SortTags.choice(key.wire)) {
                close()
                onChoose(key)
            }
        }
    }
}

@Composable
private fun Menu(
    /** Null: the icon alone. */
    words: String? = null,
    content: @Composable (close: () -> Unit) -> Unit,
) {
    var open by remember { mutableStateOf(false) }
    Box {
        val button = Modifier.testTag(SortTags.BUTTON)
        if (words == null) {
            IconButton(onClick = { open = true }, modifier = button) {
                Icon(SortIcon, contentDescription = stringResource(R.string.sort_button))
            }
        } else {
            TextButton(onClick = { open = true }, modifier = button, contentPadding = PaddingValues(start = 12.dp)) {
                Text(words, maxLines = 1)
                Spacer(Modifier.width(8.dp))
                Icon(SortIcon, contentDescription = stringResource(R.string.sort_button))
            }
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) { content { open = false } }
    }
}

@Composable
private fun Choice(
    label: String,
    active: Boolean,
    /** Null: an order that has no direction. */
    descending: Boolean?,
    tag: String,
    onClick: () -> Unit,
) {
    DropdownMenuItem(
        text = { Text(label) },
        trailingIcon = if (active && descending != null) ({ Text(arrow(descending)) }) else null,
        onClick = onClick,
        modifier = Modifier.testTag(tag),
    )
}
