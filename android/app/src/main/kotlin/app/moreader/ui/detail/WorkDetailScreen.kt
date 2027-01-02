package app.moreader.ui.detail

import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.data.model.ContributorRole
import app.moreader.data.model.ReadingDirection
import app.moreader.data.model.WorkDetail
import app.moreader.data.model.WorkItem
import app.moreader.data.repo.LoadError
import app.moreader.data.repo.SimilarBook
import app.moreader.ui.common.CenteredProgress
import app.moreader.ui.common.CoverAspect
import app.moreader.ui.common.CoverImage
import app.moreader.ui.common.LocalLibraryTap
import app.moreader.ui.common.LocalOffline
import app.moreader.ui.common.LocalShelved
import app.moreader.ui.common.MessageState
import app.moreader.ui.common.SmallChip
import app.moreader.ui.common.SourceCredit
import app.moreader.ui.common.TagChips
import app.moreader.ui.common.formatNumber
import app.moreader.ui.common.formatsLine
import app.moreader.ui.common.label
import app.moreader.ui.common.message
import app.moreader.ui.common.volumeChapterLabel
import app.moreader.ui.downloads.DownloadPromptDialog
import app.moreader.ui.library.OfflineBanner
import app.moreader.ui.similar.SimilarRow
import java.text.DateFormat
import java.util.Date

object DetailTags {
    const val TITLE = "detail-title"
    const val COVER = "detail-cover"
    const val DESCRIPTION = "detail-description"
    const val IN_STEP = "detail-in-step"
    const val SERIES = "detail-series"
    const val VOLUME = "detail-volume"
    const val ABOUT = "detail-about"

    const val CHOOSE = "detail-choose-format"
    const val PRIMARY_MISSING = "detail-missing"
    const val DOWNLOAD = "detail-download"
    const val DOWNLOAD_CHOOSE = "detail-download-choose"
    const val GEAR = "detail-gear"
    const val ADMIN_SECTION = "detail-admin"
    const val FILE_DETAILS = "detail-file-details"
    const val OPEN_IN_BROWSER = "detail-open-in-browser"
    const val IDENTIFY = "detail-identify"
    const val FOLLOW_VOICE = "detail-follow-voice"
    const val DELETE = "detail-delete"
    const val DELETE_CONFIRM = "detail-delete-confirm"

    fun deleteChoice(index: Int) = "detail-delete-choice-$index"

    const val IDENTIFIED_BY = "detail-identified-by"
    const val NEEDS_REVIEW = "detail-needs-review"
    const val SHOW_ALL = "detail-show-all"

    fun listen(itemId: Long) = "detail-listen-$itemId"

    fun read(itemId: Long) = "detail-read-$itemId"

    fun format(itemId: Long) = "detail-format-$itemId"

    fun look(itemId: Long) = "detail-look-$itemId"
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
    /** The other format's place was chosen in the Read button's menu: said before the item is opened. */
    onAskInStep: (itemId: Long) -> Unit = {},
    /** Opens a comic or an ebook in its reader; null hides the Read buttons. */
    onRead: ((WorkItem) -> Unit)? = null,
    /** "Just look" in the menu of the Read button; null: not offered. */
    onLook: ((WorkItem) -> Unit)? = null,
    onOpenSeries: (seriesId: Long) -> Unit = {},
    /** Status, rating, review, hide, folders and downloads (ADR 0014/0015); null hides them. */
    personalActions: WorkPersonalActions? = null,
    /** The book in the web client, for admins only; null for everyone else. */
    onOpenInBrowser: (() -> Unit)? = null,
    onOpenFolder: (folderId: Long) -> Unit = {},
    /** "Identify" for this book (ADR 0022); offered only when the server says this user may. */
    onIdentify: (() -> Unit)? = null,
    /** The book in the Journal, with the editor open when `edit`; null keeps the review on this page. */
    onJournal: ((edit: Boolean) -> Unit)? = null,
    /** The page of this book's clippings. */
    onClippings: () -> Unit = {},
    /** Filters the Library by a genre of the book; null: genres are only shown. */
    onGenre: ((slug: String) -> Unit)? = null,
    /** Books like this one (ADR 0027), below everything else; empty: no row. */
    similar: List<SimilarBook> = emptyList(),
    onOpenSimilar: (workId: Long) -> Unit = {},
    /** "Delete…" (ADR 0030), offered when the state has something to delete. */
    deleteActions: DeleteActions? = null,
    /** Corrects the genres and tags (ADR 0036); null: not offered. */
    onSaveAbout: ((genres: List<String>?, tags: List<String>?, asFound: Boolean) -> Unit)? = null,
    /** "Follow the voice…" for admins; null: not offered. */
    onFollowVoice: (() -> Unit)? = null,
) {
    // The gear sits in the top bar and the dialogs it opens belong to the page: one per book.
    val dialog = rememberSaveable(state.work?.summary?.id) { mutableStateOf<BookDialog?>(null) }
    Scaffold(
        modifier = modifier,
        containerColor = MaterialTheme.colorScheme.background,
        topBar = {
            val work = state.work
            if (onBack != null || work != null) {
                TopAppBar(
                    title = {},
                    navigationIcon = {
                        if (onBack != null) {
                            IconButton(onClick = onBack) {
                                Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = stringResource(R.string.back))
                            }
                        }
                    },
                    actions = {
                        if (work != null) {
                            BookGear(
                                personal = state.personal,
                                actions = personalActions,
                                openDialog = dialog,
                                onOpenInBrowser = onOpenInBrowser,
                                onIdentify = onIdentify?.takeIf { work.canIdentify },
                                onDelete = deleteActions?.onAsk?.takeIf { state.deleteChoices.isNotEmpty() },
                                offline = state.error == LoadError.Offline,
                                onRetry = onRetry,
                                onJournal = onJournal,
                                onFollowVoice = onFollowVoice,
                            )
                        }
                    },
                    // Beside the list (no Back) the screen around it has made room for the system bars already.
                    windowInsets = if (onBack != null) TopAppBarDefaults.windowInsets else WindowInsets(0),
                )
            }
        },
    ) { padding ->
        val deletion = state.deletion
        if (deletion != null && deleteActions != null) {
            DeleteBookDialog(
                state.work
                    ?.summary
                    ?.title
                    .orEmpty(),
                deletion,
                deleteActions,
            )
        }
        Column(Modifier.padding(padding).fillMaxSize()) {
            if (state.refreshing && state.work != null) LinearProgressIndicator(Modifier.fillMaxWidth())
            val work = state.work
            when {
                work != null -> {
                    if (state.error == LoadError.Offline || LocalOffline.current) {
                        OfflineBanner()
                    } else if (state.error != null) {
                        Text(
                            stringResource(R.string.detail_refresh_failed),
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.error,
                            modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
                        )
                    }
                    BoxWithConstraints(Modifier.fillMaxSize()) {
                        val sideBySide = maxWidth >= 520.dp
                        // Per book: a pane that shows another book starts at its top.
                        val scroll = rememberSaveable(work.summary.id, saver = ScrollState.Saver) { ScrollState(0) }
                        Column(
                            Modifier.verticalScroll(scroll).padding(horizontal = 16.dp, vertical = 8.dp),
                            verticalArrangement = Arrangement.spacedBy(16.dp),
                        ) {
                            val formats = formatsOf(work.items, state.progress)
                            // A tap on the cover is a tap on the main button.
                            val main = formatToOpen(formats, canRead = onRead != null)
                            val openMain = {
                                if (main != null) {
                                    if (main.audio) onListen(main.item.id) else onRead?.invoke(main.item)
                                }
                            }
                            Header(
                                work,
                                sideBySide,
                                state.personal,
                                onOpenSeries,
                                onGenre,
                                coverModifier =
                                    if (main == null) {
                                        Modifier
                                    } else {
                                        Modifier.clickable(
                                            onClickLabel = primaryLabel(main).text(),
                                            role = Role.Button,
                                            onClick = openMain,
                                        )
                                    },
                            )
                            // Keyed: on a tablet the pane is reused, and a half-done "clear the rating?" must not move to the next book.
                            key(work.summary.id) {
                                BookActions(
                                    work = work,
                                    formats = formats,
                                    files = state.files,
                                    personal = state.personal,
                                    actions = personalActions,
                                    onListen = onListen,
                                    onRead = onRead,
                                    onLook = onLook,
                                    inStep = state.inStep,
                                    onAskInStep = onAskInStep,
                                    openDialog = dialog,
                                    admin = onOpenInBrowser != null,
                                    onOpenFolder = onOpenFolder,
                                    onJournal = onJournal,
                                    onClippings = onClippings,
                                )
                            }
                            if (LocalShelved.current) {
                                val tap = LocalLibraryTap.current
                                key(work.summary.id) {
                                    if (state.personal != null && personalActions != null) {
                                        BookShelves(state.personal, personalActions, tap)
                                    }
                                    BookAbout(
                                        work,
                                        state.about,
                                        offline = state.error == LoadError.Offline || LocalOffline.current,
                                        onTap = tap,
                                        onSave = onSaveAbout?.takeIf { work.canIdentify },
                                    )
                                }
                            }
                            work.description?.let {
                                Description(it)
                                work.source?.let { source -> SourceCredit(source) }
                            }
                            key(work.summary.id) { SimilarRow(stringResource(R.string.similar_books), similar, onOpenSimilar) }
                        }
                    }
                    if (state.personal != null && personalActions != null) {
                        DownloadPromptDialog(
                            state.personal.downloadPrompt,
                            onConfirm = personalActions.onConfirmDownload,
                            onDismiss = personalActions.onDismissDownload,
                        )
                    }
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
private fun Header(
    work: WorkDetail,
    sideBySide: Boolean,
    personal: WorkPersonal?,
    onOpenSeries: (Long) -> Unit,
    onGenre: ((String) -> Unit)?,
    /** Makes the cover open the book; empty when there is nothing to open. */
    coverModifier: Modifier,
) {
    val cover: @Composable () -> Unit = {
        CoverImage(
            work.coverFullUrl,
            work.summary.title,
            Modifier
                .width(if (sideBySide) 180.dp else 200.dp)
                .aspectRatio(CoverAspect)
                .clip(RoundedCornerShape(6.dp))
                .then(coverModifier)
                .testTag(DetailTags.COVER),
        )
    }
    val facts: @Composable () -> Unit = { Facts(work, onOpenSeries, personal?.hidden == true, onGenre) }
    if (sideBySide) {
        Row(horizontalArrangement = Arrangement.spacedBy(20.dp)) {
            cover()
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) { facts() }
        }
    } else {
        Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
            cover()
            Column(verticalArrangement = Arrangement.spacedBy(6.dp)) { facts() }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Facts(
    work: WorkDetail,
    onOpenSeries: (Long) -> Unit,
    hidden: Boolean,
    onGenre: ((String) -> Unit)?,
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
        val index = series.index?.let { formatNumber(it) }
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
    val formats = if (LocalShelved.current) formatsLine(work.items.map { it.kind }.sorted()) else null
    val about =
        listOfNotNull(
            formats?.takeIf { it.isNotEmpty() },
            work.ageRating?.let { stringResource(R.string.detail_age_rating, it) },
            work.language,
            work.publishedYear?.toString(),
            work.readingDirection?.takeIf { it != ReadingDirection.Unknown }?.label(),
        )
    if (about.isNotEmpty()) {
        Text(
            about.joinToString(" · "),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.testTag(DetailTags.ABOUT),
        )
    }
    val needsReview = work.needsReview && work.canIdentify
    if (needsReview || hidden) {
        FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            if (needsReview) {
                SmallChip(
                    stringResource(R.string.detail_needs_review),
                    Modifier.testTag(DetailTags.NEEDS_REVIEW),
                    MaterialTheme.colorScheme.tertiaryContainer,
                )
            }
            if (hidden) SmallChip(stringResource(R.string.work_hidden), Modifier.testTag(PersonalTags.HIDDEN_BADGE))
        }
    }
    // With shelves they are a group of their own, under the buttons.
    if (!LocalShelved.current) TagChips(work.genres, work.tags, onGenre)
    // The server says who identified a book to admins only.
    work.identifiedAt?.let { at ->
        val day = DateFormat.getDateInstance(DateFormat.MEDIUM).format(Date(at * 1_000))
        Text(
            stringResource(
                R.string.detail_identified_by,
                work.identifiedBy ?: stringResource(R.string.detail_identified_deleted_user),
                day,
            ),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.testTag(DetailTags.IDENTIFIED_BY),
        )
    }
}

/** Plain text, folded when it is long. */
@Composable
internal fun Description(
    text: String,
    lines: Int = DESCRIPTION_LINES,
) {
    var expanded by rememberSaveable(text) { mutableStateOf(false) }
    var overflows by remember(text) { mutableStateOf(false) }
    Column {
        Text(
            text,
            style = MaterialTheme.typography.bodyMedium,
            maxLines = if (expanded) Int.MAX_VALUE else lines,
            overflow = TextOverflow.Ellipsis,
            onTextLayout = { if (!expanded) overflows = it.hasVisualOverflow },
            modifier = Modifier.testTag(DetailTags.DESCRIPTION),
        )
        if (overflows || expanded) {
            TextButton(onClick = { expanded = !expanded }, modifier = Modifier.testTag(DetailTags.SHOW_ALL)) {
                Text(stringResource(if (expanded) R.string.show_less else R.string.show_all))
            }
        }
    }
}

private const val DESCRIPTION_LINES = 6
