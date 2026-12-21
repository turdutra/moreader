package app.moreader.ui.detail

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.data.db.DownloadEntity
import app.moreader.data.model.ContributorRole
import app.moreader.data.model.ItemKind
import app.moreader.data.model.ItemProgress
import app.moreader.data.model.ReadingDirection
import app.moreader.data.model.WorkDetail
import app.moreader.data.model.WorkItem
import app.moreader.data.repo.toBookFormat
import app.moreader.ui.common.CenteredProgress
import app.moreader.ui.common.CoverAspect
import app.moreader.ui.common.CoverImage
import app.moreader.ui.common.MessageState
import app.moreader.ui.common.formatClock
import app.moreader.ui.common.formatDuration
import app.moreader.ui.common.label
import app.moreader.ui.common.message
import app.moreader.ui.common.ratingStars
import app.moreader.ui.common.ratingText
import app.moreader.ui.common.volumeChapterLabel
import app.moreader.ui.downloads.DownloadControl
import app.moreader.ui.downloads.DownloadPromptDialog

object DetailTags {
    const val TITLE = "detail-title"
    const val DESCRIPTION = "detail-description"
    const val SERIES = "detail-series"
    const val VOLUME = "detail-volume"
    const val DIRECTION = "detail-direction"
    const val GENRES = "detail-genres"
    const val TAGS = "detail-tags"

    fun listen(itemId: Long) = "detail-listen-$itemId"

    fun read(itemId: Long) = "detail-read-$itemId"
}

/** The detail of a work. [onBack] is null in the tablet's detail pane, which has no back button. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun WorkDetailScreen(
    state: WorkDetailState,
    onRetry: () -> Unit,
    onBack: (() -> Unit)?,
    modifier: Modifier = Modifier,
    onListen: (itemId: Long) -> Unit = {},
    /** Opens a comic or an ebook in its reader; null hides the Read buttons. */
    onRead: ((WorkItem) -> Unit)? = null,
    onOpenSeries: (seriesId: Long) -> Unit = {},
    /** Status, rating, review, hide, folders and downloads (ADR 0014/0015); null hides them. */
    personalActions: WorkPersonalActions? = null,
) {
    Scaffold(
        modifier = modifier,
        containerColor = MaterialTheme.colorScheme.background,
        topBar = {
            if (onBack != null) {
                TopAppBar(
                    title = {},
                    navigationIcon = {
                        IconButton(onClick = onBack) {
                            Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = stringResource(R.string.back))
                        }
                    },
                )
            }
        },
    ) { padding ->
        Column(Modifier.padding(padding).fillMaxSize()) {
            if (state.refreshing && state.work != null) LinearProgressIndicator(Modifier.fillMaxWidth())
            val work = state.work
            when {
                work != null -> {
                    if (state.error != null) {
                        Text(
                            stringResource(R.string.detail_refresh_failed),
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.error,
                            modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
                        )
                    }
                    DetailBody(work, state.progress, onListen, onRead, onOpenSeries, state.personal, personalActions)
                }

                state.error != null -> {
                    MessageState(
                        title = stringResource(R.string.error_unexpected),
                        body = state.error.message(),
                        actionLabel = stringResource(R.string.retry),
                        onAction = onRetry,
                    )
                }

                else -> {
                    CenteredProgress()
                }
            }
        }
    }
}

@Composable
private fun DetailBody(
    work: WorkDetail,
    progress: Map<Long, ItemProgress>,
    onListen: (Long) -> Unit,
    onRead: ((WorkItem) -> Unit)?,
    onOpenSeries: (Long) -> Unit,
    personal: WorkPersonal?,
    personalActions: WorkPersonalActions?,
) {
    val summary = work.summary
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val sideBySide = maxWidth >= 520.dp
        Column(
            Modifier.verticalScroll(rememberScrollState()).padding(horizontal = 16.dp, vertical = 8.dp),
            verticalArrangement = Arrangement.spacedBy(20.dp),
        ) {
            val header: @Composable () -> Unit = {
                CoverImage(
                    work.coverFullUrl,
                    summary.title,
                    Modifier.width(if (sideBySide) 180.dp else 200.dp).aspectRatio(CoverAspect),
                )
            }
            if (sideBySide) {
                Row(horizontalArrangement = Arrangement.spacedBy(20.dp)) {
                    header()
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) { Facts(work, onOpenSeries, personal) }
                }
            } else {
                Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    header()
                    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) { Facts(work, onOpenSeries, personal) }
                }
            }
            if (personal != null && personalActions != null) PersonalSection(personal, personalActions)
            work.description?.let {
                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text(stringResource(R.string.detail_description), style = MaterialTheme.typography.titleMedium)
                    Text(it, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.testTag(DetailTags.DESCRIPTION))
                }
            }
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(stringResource(R.string.detail_formats), style = MaterialTheme.typography.titleMedium)
                if (work.items.isEmpty() && work.hasDetail) {
                    Text(stringResource(R.string.detail_no_items), color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
                work.items.forEach { ItemRow(it, progress[it.id], onListen, onRead, personal?.downloads?.get(it.id), personalActions) }
            }
        }
    }
    if (personal != null && personalActions != null) {
        DownloadPromptDialog(
            personal.downloadPrompt,
            onConfirm = personalActions.onConfirmDownload,
            onDismiss = personalActions.onDismissDownload,
        )
    }
}

/** "Read", "Continue at 42%" or "Read again" (an item that was read to the end). */
@Composable
private fun readLabel(percent: Double?): String =
    when {
        percent == null || percent < 1.0 -> stringResource(R.string.read_start)
        percent >= 99.5 -> stringResource(R.string.read_again)
        else -> stringResource(R.string.read_continue, percent.toInt())
    }

@Composable
private fun Facts(
    work: WorkDetail,
    onOpenSeries: (Long) -> Unit,
    personal: WorkPersonal?,
) {
    val summary = work.summary
    Text(
        summary.title,
        style = MaterialTheme.typography.headlineSmall,
        modifier = Modifier.testTag(DetailTags.TITLE),
    )
    summary.subtitle?.let { Text(it, style = MaterialTheme.typography.titleMedium) }
    summary.credited(ContributorRole.Author).takeIf { it.isNotEmpty() }?.let {
        Text(stringResource(R.string.detail_authors, it.joinToString(", ") { c -> c.name }))
    }
    summary.credited(ContributorRole.Narrator).takeIf { it.isNotEmpty() }?.let {
        Text(stringResource(R.string.detail_narrators, it.joinToString(", ") { c -> c.name }))
    }
    summary.credited(ContributorRole.Translator).takeIf { it.isNotEmpty() }?.let {
        Text(stringResource(R.string.detail_translators, it.joinToString(", ") { c -> c.name }))
    }
    summary.series?.let { series ->
        val index = series.index?.let { if (it % 1.0 == 0.0) it.toInt().toString() else it.toString() }
        Text(
            if (index != null) {
                stringResource(R.string.detail_series, series.name, index)
            } else {
                stringResource(R.string.detail_series_no_index, series.name)
            },
            color = MaterialTheme.colorScheme.primary,
            modifier = Modifier.clickable { onOpenSeries(series.id) }.testTag(DetailTags.SERIES),
        )
    }
    volumeChapterLabel(summary.volumeNumber, summary.chapterNumber)?.let {
        Text(it, style = MaterialTheme.typography.titleSmall, modifier = Modifier.testTag(DetailTags.VOLUME))
    }
    work.readingDirection?.takeIf { it != ReadingDirection.Unknown }?.let {
        Text(stringResource(R.string.detail_reading_direction, it.label()), modifier = Modifier.testTag(DetailTags.DIRECTION))
    }
    work.ageRating?.let { Text(stringResource(R.string.detail_age_rating, it), style = MaterialTheme.typography.bodySmall) }
    if (work.genres.isNotEmpty()) {
        Text(
            stringResource(R.string.detail_genres, work.genres.joinToString(", ")),
            style = MaterialTheme.typography.bodySmall,
            modifier = Modifier.testTag(DetailTags.GENRES),
        )
    }
    if (work.tags.isNotEmpty()) {
        Text(
            stringResource(R.string.detail_tags, work.tags.joinToString(", ")),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.testTag(DetailTags.TAGS),
        )
    }
    // What was changed on this phone shows before the server's cached answer does.
    (personal?.review?.ratingHalfStars ?: summary.ratingHalfStars)?.let {
        val spoken = stringResource(R.string.detail_rating_description, ratingText(it))
        Text(
            stringResource(R.string.detail_rating) + ": " + ratingStars(it) + " (" + ratingText(it) + ")",
            color = MaterialTheme.colorScheme.primary,
            modifier = Modifier.semantics { contentDescription = spoken },
        )
    }
    (personal?.status ?: summary.readStatus)?.let { Text(it.label(), style = MaterialTheme.typography.labelLarge) }
    val facts =
        listOfNotNull(
            work.publishedYear?.let { stringResource(R.string.detail_published, it) },
            work.language?.let { stringResource(R.string.detail_language, it) },
            work.isbn?.let { "ISBN $it" },
            work.asin?.let { "ASIN $it" },
        )
    if (facts.isNotEmpty()) {
        Text(
            facts.joinToString(" · "),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

@Composable
private fun ItemRow(
    item: WorkItem,
    progress: ItemProgress?,
    onListen: (Long) -> Unit,
    onRead: ((WorkItem) -> Unit)?,
    download: DownloadEntity? = null,
    personalActions: WorkPersonalActions? = null,
) {
    Card(colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainer)) {
        Column(Modifier.fillMaxWidth().padding(12.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(item.kind.label(), style = MaterialTheme.typography.titleSmall)
            HorizontalDivider(Modifier.padding(vertical = 4.dp))
            val details =
                listOfNotNull(
                    item.durationSeconds?.let { formatDuration(it) },
                    item.pages?.let { pluralStringResource(R.plurals.detail_pages, it, it) },
                    pluralStringResource(R.plurals.detail_files, item.filesCount, item.filesCount),
                    if (item.missing) stringResource(R.string.work_missing) else null,
                )
            Text(
                details.joinToString(" · "),
                style = MaterialTheme.typography.bodySmall,
                color = if (item.missing) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant,
            )
            if (!item.missing && item.kind == ItemKind.Audio) {
                val at = progress?.takeIf { !it.finished }?.positionSeconds?.takeIf { it >= 1.0 }
                Button(onClick = { onListen(item.id) }, modifier = Modifier.padding(top = 8.dp).testTag(DetailTags.listen(item.id))) {
                    Icon(Icons.Filled.PlayArrow, contentDescription = null)
                    Text(
                        if (at !=
                            null
                        ) {
                            stringResource(R.string.action_listen_continue, formatClock(at))
                        } else {
                            stringResource(R.string.action_listen)
                        },
                    )
                }
            }
            if (onRead != null && !item.missing && (item.kind == ItemKind.Comic || item.kind.toBookFormat() != null)) {
                Button(onClick = { onRead(item) }, modifier = Modifier.padding(top = 8.dp).testTag(DetailTags.read(item.id))) {
                    Text(readLabel(progress?.percent))
                }
                if (item.kind == ItemKind.Comic) {
                    progress?.takeIf { it.percent > 0 }?.let {
                        LinearProgressIndicator(progress = {
                            (it.percent / 100).toFloat().coerceIn(0f, 1f)
                        }, modifier = Modifier.fillMaxWidth().padding(top = 4.dp))
                    }
                }
            }
            if (personalActions != null && !item.missing &&
                (item.kind == ItemKind.Audio || item.kind == ItemKind.Comic || item.kind.toBookFormat() != null)
            ) {
                DownloadControl(
                    row = download,
                    onDownload = { personalActions.onDownload(item) },
                    onRemove = { personalActions.onRemoveDownload(item.id) },
                    onRetry = { personalActions.onRetryDownload(item.id) },
                    modifier = Modifier.padding(top = 8.dp),
                    itemId = item.id,
                )
            }
        }
    }
}
