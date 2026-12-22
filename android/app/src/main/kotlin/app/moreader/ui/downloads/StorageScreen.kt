package app.moreader.ui.downloads

import android.net.Uri
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.moreader.AccountServices
import app.moreader.R
import app.moreader.data.db.DownloadEntity
import app.moreader.data.download.waitsItsTurn
import app.moreader.data.phone.PhoneIds
import kotlinx.coroutines.launch

/** "Downloads and storage", over everything this device knows: nothing here waits for the server. */
@Composable
fun StorageRoute(
    account: AccountServices,
    viewModel: DownloadsViewModel,
    onBack: () -> Unit,
    onOpenBooks: () -> Unit,
) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    Page(R.string.downloads_and_storage, DownloadsTags.STORAGE_BACK, onBack) { modifier ->
        StorageScreen(
            state = state,
            coverUrl = coverUrls(account),
            actions = DownloadsActions(viewModel::delete, viewModel::retry, onOpen = {}, onSort = viewModel::setSort),
            settingsActions =
                DownloadSettingsActions(
                    onWifiOnly = viewModel::setWifiOnly,
                    onLimitGb = viewModel::setLimitGb,
                    onComicWidth = viewModel::setComicWidth,
                    onAfterFinish = viewModel::setAfterFinish,
                    onCheckPhoneBooks = viewModel::setCheckPhoneBooks,
                ),
            onOpenBooks = onOpenBooks,
            modifier = modifier,
            background = { BackgroundDownloadsSection() },
        )
    }
}

/** The books on this device, with what can be done to them. */
@Composable
fun PhoneBooksRoute(
    account: AccountServices,
    viewModel: DownloadsViewModel,
    onBack: () -> Unit,
    onOpen: (DownloadEntity) -> Unit,
) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    Page(
        R.string.downloads_books_title,
        DownloadsTags.BOOKS_BACK,
        onBack,
        actions = { DownloadsTopActions(state, viewModel::check, viewModel::removeFinished, viewModel::deleteAll) },
    ) { modifier ->
        DownloadsScreen(
            state = state,
            coverUrl = coverUrls(account),
            actions =
                DownloadsActions(
                    onDelete = viewModel::delete,
                    onRetry = viewModel::retry,
                    onOpen = onOpen,
                    onSort = viewModel::setSort,
                    onPhoneFinished = viewModel::setPhoneBookFinished,
                    onLookUp = viewModel::lookUp,
                    onDismissLinkResult = viewModel::dismissLinkResult,
                    onDismissCheck = viewModel::dismissCheck,
                ),
            modifier = modifier,
        )
    }
}

/** The cover kept on the device, else the server's. */
private fun coverUrls(account: AccountServices): (DownloadEntity) -> String? =
    { row ->
        val local =
            if (PhoneIds.isPhone(row.itemId)) {
                account.phoneBooks?.coverFile(row.itemId)
            } else {
                account.downloads.coverFile(row.itemId)
            }
        local?.let { Uri.fromFile(it).toString() }
            ?: row.coverPath?.let { account.api.resolve(it, mapOf("size" to "thumb")).toString() }
    }

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun Page(
    title: Int,
    backTag: String,
    onBack: () -> Unit,
    actions: @Composable () -> Unit = {},
    content: @Composable (Modifier) -> Unit,
) {
    Scaffold(
        containerColor = MaterialTheme.colorScheme.background,
        topBar = {
            TopAppBar(
                title = { Text(stringResource(title)) },
                navigationIcon = {
                    IconButton(onClick = onBack, modifier = Modifier.testTag(backTag)) {
                        Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = stringResource(R.string.back))
                    }
                },
                actions = { actions() },
            )
        },
    ) { padding -> content(Modifier.padding(padding)) }
}

/**
 * The space used and what blocks downloads, what is running, waiting or failed, the way to the books on the phone, and
 * the download settings.
 */
@Composable
fun StorageScreen(
    state: DownloadsState,
    coverUrl: (DownloadEntity) -> String?,
    actions: DownloadsActions,
    settingsActions: DownloadSettingsActions,
    onOpenBooks: () -> Unit,
    modifier: Modifier = Modifier,
    backgroundRestricted: Boolean = rememberBackgroundRestricted(),
    /** The "Background downloads" section (it reads system state, so the caller gives it). */
    background: @Composable () -> Unit = {},
) {
    var dismissed by rememberSaveable { mutableStateOf<String?>(null) }
    val blocked = blockedBy(state, backgroundRestricted)?.takeIf { it.name != dismissed }
    val queue = state.unfinished
    val list = rememberLazyListState()
    val scope = rememberCoroutineScope()
    // Used space, the blocked line, the queue, the books, then the settings and the background section.
    val settingsIndex = 1 + (if (blocked != null) 1 else 0) + queue.size + 1
    LazyColumn(modifier.fillMaxSize().testTag(DownloadsTags.STORAGE), list, verticalArrangement = Arrangement.spacedBy(8.dp)) {
        item { StorageUsed(state) }
        blocked?.let { reason ->
            item {
                BlockedLine(
                    reason,
                    onOpen = {
                        val target = settingsIndex + if (reason == DownloadsBlocked.Restricted) 1 else 0
                        scope.launch { list.animateScrollToItem(target) }
                    },
                    onDismiss = { dismissed = reason.name },
                )
            }
        }
        items(queue, key = { it.itemId }) { row ->
            DownloadRow(row, waitsItsTurn(row, state.items), coverUrl(row), actions)
        }
        item {
            ListItem(
                headlineContent = { Text(stringResource(R.string.downloads_books, state.onPhone.size)) },
                trailingContent = { Icon(Icons.AutoMirrored.Filled.KeyboardArrowRight, contentDescription = null) },
                colors = ListItemDefaults.colors(containerColor = MaterialTheme.colorScheme.background),
                modifier = Modifier.clickable(onClick = onOpenBooks).testTag(DownloadsTags.BOOKS),
            )
        }
        item {
            Text(
                stringResource(R.string.downloads_settings),
                Modifier.padding(horizontal = 16.dp),
                style = MaterialTheme.typography.titleMedium,
            )
            DownloadSettingsCard(state.settings, settingsActions)
        }
        item { background() }
    }
}
