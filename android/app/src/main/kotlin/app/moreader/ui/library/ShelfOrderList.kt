package app.moreader.ui.library

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.KeyboardArrowUp
import androidx.compose.material3.Checkbox
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.ui.common.CoverAspect
import app.moreader.ui.common.CoverImage
import app.moreader.ui.common.formatsLine
import app.moreader.ui.common.notOnPhone

object ShelfOrderTags {
    const val LIST = "shelf-order"

    fun up(id: Long) = "shelf-order-up-$id"

    fun down(id: Long) = "shelf-order-down-$id"

    fun remove(id: Long) = "shelf-order-remove-$id"
}

/** "My order": a reading list's books as it keeps them, moved one place at a time. */
@Composable
fun ShelfOrderList(
    order: ShelfOrder,
    onOpenWork: (Long) -> Unit,
    onMove: (workId: Long, delta: Int) -> Unit,
    onRemove: (workId: Long) -> Unit,
    modifier: Modifier = Modifier,
    selection: CardSelection? = null,
    heading: (@Composable () -> Unit)? = null,
) {
    LazyColumn(modifier.fillMaxSize().testTag(ShelfOrderTags.LIST)) {
        // Also in the way back to another order: left out only when there is nothing to list.
        if (heading != null && (order.books.isNotEmpty() || order.unknown > 0)) {
            item(key = "heading") { Box(Modifier.padding(horizontal = 16.dp)) { heading() } }
        }
        if (order.unknown > 0) {
            item(key = "unknown") {
                Text(
                    pluralStringResource(R.plurals.folder_unknown_works, order.unknown, order.unknown),
                    Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
                    style = MaterialTheme.typography.bodySmall,
                )
            }
        }
        items(order.books, key = { it.id }) { work ->
            val away = notOnPhone(work.id)
            val selecting = selection?.active == true
            Row(
                Modifier
                    .fillMaxWidth()
                    .testTag("work-${work.id}")
                    .clickable { if (selecting) selection?.onToggle?.invoke(work.id) else onOpenWork(work.id) }
                    .alpha(if (away) 0.4f else 1f)
                    .padding(horizontal = 16.dp, vertical = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                if (selecting) Checkbox(checked = work.id in selection!!.ids, onCheckedChange = null)
                CoverImage(work.coverUrl, work.title, Modifier.width(44.dp).aspectRatio(CoverAspect))
                Column(Modifier.weight(1f)) {
                    Text(work.title, style = MaterialTheme.typography.titleSmall, maxLines = 2)
                    Text(
                        if (away) stringResource(R.string.not_on_phone) else work.authorsLine,
                        style = MaterialTheme.typography.bodySmall,
                        maxLines = 1,
                    )
                    Text(
                        formatsLine(work.kinds),
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.primary,
                    )
                }
                if (!selecting && order.movable) {
                    IconButton(onClick = { onMove(work.id, -1) }, modifier = Modifier.testTag(ShelfOrderTags.up(work.id))) {
                        Icon(
                            Icons.Filled.KeyboardArrowUp,
                            contentDescription = stringResource(R.string.shelf_move_earlier, work.title),
                        )
                    }
                    IconButton(onClick = { onMove(work.id, 1) }, modifier = Modifier.testTag(ShelfOrderTags.down(work.id))) {
                        Icon(
                            Icons.Filled.KeyboardArrowDown,
                            contentDescription = stringResource(R.string.shelf_move_later, work.title),
                        )
                    }
                }
                if (!selecting) {
                    IconButton(onClick = { onRemove(work.id) }, modifier = Modifier.testTag(ShelfOrderTags.remove(work.id))) {
                        Icon(Icons.Filled.Close, contentDescription = stringResource(R.string.shelf_remove_from))
                    }
                }
            }
        }
    }
}
