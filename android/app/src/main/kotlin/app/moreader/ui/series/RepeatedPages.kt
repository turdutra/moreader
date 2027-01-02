package app.moreader.ui.series

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.data.api.MoreaderApi
import app.moreader.data.api.RepeatedGroupDto
import app.moreader.data.repo.LoadError
import app.moreader.data.repo.toLoadError
import app.moreader.ui.common.CenteredProgress
import app.moreader.ui.common.message
import coil3.ImageLoader
import coil3.compose.AsyncImage
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

/**
 * "Repeated pages" of a series (ADR 0039 slice 13): the pictures that are in several of its comics, each with a picture,
 * and whether they are skipped.
 */
@Composable
fun RepeatedPagesDialog(
    api: MoreaderApi,
    seriesId: Long,
    imageLoader: ImageLoader,
    onDismiss: () -> Unit,
) {
    var groups by remember { mutableStateOf<List<RepeatedGroupDto>?>(null) }
    var failure by remember { mutableStateOf<LoadError?>(null) }
    var busy by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()

    suspend fun ask(change: suspend () -> Unit) {
        busy = true
        failure = null
        try {
            change()
            // Two rows with one key end the app.
            groups = api.repeatedPages(seriesId).groups.distinctBy { it.sample }
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            failure = e.toLoadError()
        }
        busy = false
    }
    LaunchedEffect(seriesId) { ask {} }

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.repeated_pages)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(stringResource(R.string.repeated_pages_help), style = MaterialTheme.typography.bodySmall)
                failure?.let { Text(it.message(), color = MaterialTheme.colorScheme.error) }
                val found = groups
                when {
                    found == null -> {
                        if (failure == null) CenteredProgress(Modifier.height(96.dp))
                    }

                    found.isEmpty() -> {
                        Text(stringResource(R.string.repeated_none))
                    }

                    else -> {
                        LazyColumn(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                            items(found, key = { "${it.sample.itemId}:${it.sample.index}" }) { group ->
                                GroupRow(group, api, imageLoader, enabled = !busy) {
                                    val (item, index) = group.sample
                                    scope.launch {
                                        ask { if (group.hidden) api.showPage(item, index) else api.hidePage(item, index) }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.hide_page_ok)) } },
    )
}

@Composable
private fun GroupRow(
    group: RepeatedGroupDto,
    api: MoreaderApi,
    imageLoader: ImageLoader,
    enabled: Boolean,
    onToggle: () -> Unit,
) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        AsyncImage(
            model = api.pageUrl(group.sample.itemId, group.sample.index, THUMBNAIL_WIDTH).toString(),
            contentDescription = null,
            imageLoader = imageLoader,
            modifier = Modifier.width(56.dp).height(80.dp),
        )
        Column(Modifier.weight(1f)) {
            Text(pluralStringResource(R.plurals.repeated_in, group.count, group.count))
            Text(
                group.pages.joinToString { it.label },
                style = MaterialTheme.typography.bodySmall,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
            if (group.hidden) {
                Text(stringResource(R.string.repeated_hidden), style = MaterialTheme.typography.labelSmall)
            }
        }
        TextButton(onClick = onToggle, enabled = enabled) {
            Text(stringResource(if (group.hidden) R.string.repeated_show else R.string.hide_page_confirm))
        }
    }
}

private const val THUMBNAIL_WIDTH = 200
