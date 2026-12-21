package app.moreader.ui.phone

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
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
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import app.moreader.AccountServices
import app.moreader.R
import app.moreader.data.db.PhoneBookEntity
import app.moreader.data.download.FinishedDownloads
import app.moreader.data.journal.Clipping
import app.moreader.data.journal.ClippingRepository
import app.moreader.data.model.ClippingKind
import app.moreader.data.model.ItemKind
import app.moreader.data.model.WorkItem
import app.moreader.data.phone.LinkResult
import app.moreader.data.phone.PhoneBooks
import app.moreader.data.phone.PhoneLinker
import app.moreader.ui.common.CenteredProgress
import app.moreader.ui.common.CoverAspect
import app.moreader.ui.common.CoverImage
import app.moreader.ui.common.MessageState
import app.moreader.ui.common.formatBytes
import app.moreader.ui.common.label
import app.moreader.ui.downloads.ConfirmRemoval
import app.moreader.ui.downloads.DownloadsTags
import app.moreader.ui.downloads.LinkResultDialog
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch

object PhoneBookTags {
    const val SCREEN = "phone-book"
    const val PRIMARY = "phone-book-primary"
    const val MENU = "phone-book-menu"
    const val FINISHED = "phone-book-finished"
    const val LOOK_UP = "phone-book-look-up"
    const val REMOVE = "phone-book-remove"
    const val REMOVE_CONFIRM = "phone-book-remove-confirm"

    fun clipping(id: String) = "phone-book-clipping-$id"
}

/** What the page of a book from the phone shows. */
data class PhoneBookState(
    /** Null: not loaded yet, or the book is gone. */
    val book: PhoneBookEntity? = null,
    val loaded: Boolean = false,
    val clippings: List<Clipping> = emptyList(),
    val coverUrl: String? = null,
    val linkResult: LinkResult? = null,
)

class PhoneBookActions(
    val onPrimary: () -> Unit,
    val onFinished: (Boolean) -> Unit,
    val onLookUp: () -> Unit,
    val onRemove: () -> Unit,
    val onDismissLink: () -> Unit,
    val onOpenClipping: (Clipping) -> Unit,
)

/** The page of one book from the phone: what the app knows of it, with the local copy of its notes (ADR 0024). */
class PhoneBookViewModel(
    private val itemId: Long,
    private val books: PhoneBooks,
    private val linker: PhoneLinker?,
    private val finished: FinishedDownloads,
    clippings: ClippingRepository,
) : ViewModel() {
    private val link = MutableStateFlow<LinkResult?>(null)

    val state: StateFlow<PhoneBookState> =
        combine(books.observe(itemId), clippings.observeItem(itemId), link) { book, notes, linked ->
            PhoneBookState(
                book,
                true,
                notes,
                books.coverFile(itemId)?.let {
                    android.net.Uri
                        .fromFile(it)
                        .toString()
                },
                linked,
            )
        }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), PhoneBookState())

    fun setFinished(value: Boolean) {
        viewModelScope.launch { finished.onPhoneBookFinished(itemId, value) }
    }

    fun lookUp() {
        val source = linker ?: return
        viewModelScope.launch { link.value = source.link(itemId) }
    }

    fun dismissLink() {
        link.value = null
    }

    fun remove() {
        viewModelScope.launch { books.delete(itemId) }
    }
}

/**
 * The page of a book from the phone, in the Library's place for a work: a simple one (cover, title, author, format and
 * size, Read or Listen, its clippings), with a menu for marking it finished, looking it up on the server and removing it.
 */
@Composable
fun PhoneBookRoute(
    account: AccountServices,
    session: app.moreader.data.repo.ActiveSession,
    itemId: Long,
    onBack: (() -> Unit)?,
    onRead: (WorkItem, title: String) -> Unit,
    onListen: (Long) -> Unit,
    onOpenClipping: (Clipping, title: String) -> Unit,
) {
    val books = account.phoneBooks ?: return
    val viewModel: PhoneBookViewModel =
        viewModel(
            key = "phone-book-${session.serverId}-${session.signedInAt}-$itemId",
            factory =
                viewModelFactory {
                    initializer { PhoneBookViewModel(itemId, books, account.phoneLinker, account.finished, account.clippings) }
                },
        )
    val state by viewModel.state.collectAsStateWithLifecycle()
    val book = state.book
    PhoneBookScreen(
        state = state,
        actions =
            PhoneBookActions(
                onPrimary = {
                    val kind = ItemKind.entries.firstOrNull { it.wire == book?.kind } ?: ItemKind.Unknown
                    if (kind == ItemKind.Audio) {
                        onListen(itemId)
                    } else {
                        // What the Library's Read does with a server item: the reader of its kind.
                        onRead(WorkItem(itemId, 0, kind, 1, false, book?.addedAt ?: 0, null, null), book?.title.orEmpty())
                    }
                },
                onFinished = viewModel::setFinished,
                onLookUp = viewModel::lookUp,
                onRemove = viewModel::remove,
                onDismissLink = viewModel::dismissLink,
                onOpenClipping = { onOpenClipping(it, book?.title.orEmpty()) },
            ),
        onBack = onBack,
    )
}

@Composable
fun PhoneBookScreen(
    state: PhoneBookState,
    actions: PhoneBookActions,
    onBack: (() -> Unit)?,
    modifier: Modifier = Modifier,
) {
    val book = state.book
    Column(modifier.fillMaxSize().testTag(PhoneBookTags.SCREEN)) {
        if (onBack != null) {
            IconButton(onClick = onBack) {
                Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = stringResource(R.string.back))
            }
        }
        when {
            book != null -> {
                PhoneBookContent(book, state, actions)
            }

            state.loaded -> {
                // Removed, or linked to the server's copy meanwhile.
                MessageState(stringResource(R.string.phone_book_gone), null)
                LaunchedEffect(Unit) { if (onBack != null && state.linkResult == null) onBack() }
            }

            // Room has not answered yet: not an empty page.
            else -> {
                CenteredProgress()
            }
        }
    }
    state.linkResult?.let { LinkResultDialog(it, actions.onDismissLink) }
}

@Composable
private fun PhoneBookContent(
    book: PhoneBookEntity,
    state: PhoneBookState,
    actions: PhoneBookActions,
) {
    var menu by remember { mutableStateOf(false) }
    var confirmRemove by remember { mutableStateOf(false) }
    val kind = ItemKind.entries.firstOrNull { it.wire == book.kind } ?: ItemKind.Unknown
    Column(Modifier.verticalScroll(rememberScrollState()).padding(16.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
        Row(horizontalArrangement = Arrangement.spacedBy(16.dp)) {
            Box {
                CoverImage(state.coverUrl, book.title, Modifier.width(120.dp).aspectRatio(CoverAspect))
                PhoneBadge(Modifier.align(Alignment.TopEnd).padding(4.dp))
            }
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text(book.title, style = MaterialTheme.typography.titleLarge)
                if (book.author.isNotEmpty()) Text(book.author, style = MaterialTheme.typography.bodyMedium)
                Text(
                    kind.label() + " · " + formatBytes(book.bytes),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                Text(
                    stringResource(if (book.finished) R.string.phone_finished else R.string.phone_chip),
                    style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.primary,
                )
            }
        }
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Button(onClick = actions.onPrimary, modifier = Modifier.weight(1f).testTag(PhoneBookTags.PRIMARY)) {
                Text(stringResource(if (kind == ItemKind.Audio) R.string.action_listen else R.string.read_start))
            }
            Box {
                IconButton(onClick = { menu = true }, modifier = Modifier.testTag(PhoneBookTags.MENU)) {
                    Icon(Icons.Filled.MoreVert, contentDescription = stringResource(R.string.downloads_more))
                }
                DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                    DropdownMenuItem(
                        text = {
                            Text(
                                stringResource(if (book.finished) R.string.phone_mark_unfinished else R.string.phone_mark_finished),
                            )
                        },
                        modifier = Modifier.testTag(PhoneBookTags.FINISHED),
                        onClick = {
                            menu = false
                            actions.onFinished(!book.finished)
                        },
                    )
                    DropdownMenuItem(
                        text = { Text(stringResource(R.string.phone_look_up)) },
                        modifier = Modifier.testTag(PhoneBookTags.LOOK_UP),
                        onClick = {
                            menu = false
                            actions.onLookUp()
                        },
                    )
                    DropdownMenuItem(
                        text = { Text(stringResource(R.string.finished_remove)) },
                        modifier = Modifier.testTag(PhoneBookTags.REMOVE),
                        onClick = {
                            menu = false
                            confirmRemove = true
                        },
                    )
                }
            }
        }
        Text(stringResource(R.string.phone_book_clippings), style = MaterialTheme.typography.titleMedium)
        if (state.clippings.isEmpty()) {
            Text(
                stringResource(R.string.phone_book_no_clippings),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        state.clippings.forEach { clipping -> ClippingLine(clipping, actions.onOpenClipping) }
    }
    if (confirmRemove) {
        ConfirmRemoval(
            title = stringResource(R.string.phone_remove_title),
            body = stringResource(R.string.phone_remove_body, book.title),
            action = stringResource(R.string.finished_remove),
            tag = PhoneBookTags.REMOVE_CONFIRM,
            onConfirm = actions.onRemove,
            onDismiss = { confirmRemove = false },
        )
    }
}

/** One clipping of the book as words: the quote, the page or the moment, and the note. A tap opens the book there. */
@Composable
private fun ClippingLine(
    clipping: Clipping,
    onOpen: (Clipping) -> Unit,
) {
    Card(
        onClick = { onOpen(clipping) },
        modifier = Modifier.fillMaxWidth().testTag(PhoneBookTags.clipping(clipping.id)),
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainer),
    ) {
        Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            when (clipping.kind) {
                ClippingKind.Quote -> {
                    Text("“${clipping.quote.orEmpty()}”", style = MaterialTheme.typography.bodyMedium, maxLines = 4)
                }

                ClippingKind.Page, ClippingKind.Region -> {
                    Text(
                        stringResource(R.string.phone_clipping_page, (clipping.pageIndex ?: 0) + 1),
                        style = MaterialTheme.typography.bodyMedium,
                    )
                }

                ClippingKind.Moment -> {
                    Text(
                        stringResource(
                            R.string.clipping_moment,
                            app.moreader.ui.common
                                .formatClock(clipping.positionS ?: 0.0),
                            (clipping.spanS ?: 30.0).toInt(),
                        ),
                        style = MaterialTheme.typography.bodyMedium,
                    )
                }

                ClippingKind.Unknown -> {}
            }
            clipping.note?.let {
                Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
    }
}
