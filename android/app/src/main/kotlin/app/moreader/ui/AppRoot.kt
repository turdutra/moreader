package app.moreader.ui

import android.Manifest
import android.content.pm.PackageManager
import android.os.Build
import android.widget.Toast
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.annotation.StringRes
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.List
import androidx.compose.material.icons.filled.Done
import androidx.compose.material.icons.filled.Menu
import androidx.compose.material.icons.filled.Star
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.VerticalDivider
import androidx.compose.material3.adaptive.currentWindowAdaptiveInfoV2
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import androidx.navigation.NavType
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.currentBackStackEntryAsState
import androidx.navigation.compose.rememberNavController
import androidx.navigation.navArgument
import androidx.paging.compose.collectAsLazyPagingItems
import androidx.window.core.layout.WindowSizeClass
import app.moreader.AccountServices
import app.moreader.AppContainer
import app.moreader.R
import app.moreader.audio.PlaybackPort
import app.moreader.audio.PlayerUiState
import app.moreader.audio.ReadAloudController
import app.moreader.comic.ComicSettingsStore
import app.moreader.data.api.MoreaderApi
import app.moreader.data.download.DownloadSettingsStore
import app.moreader.data.download.OpenBooks
import app.moreader.data.model.ItemKind
import app.moreader.data.model.Role
import app.moreader.data.model.SeriesVolume
import app.moreader.data.model.WorkItem
import app.moreader.data.phone.PhoneIds
import app.moreader.data.phone.PhoneImporter
import app.moreader.data.repo.ActiveSession
import app.moreader.data.repo.BookRepository
import app.moreader.data.repo.LibraryRepository
import app.moreader.data.repo.SeriesRepository
import app.moreader.data.repo.SessionManager
import app.moreader.data.repo.SessionState
import app.moreader.data.repo.toBookFormat
import app.moreader.data.sync.MarkRefusal
import app.moreader.data.sync.OutboxKinds
import app.moreader.feature.reader.prefs.ReaderPrefsStore
import app.moreader.feature.reader.speech.ReadAloud
import app.moreader.ui.annotations.ExportDialog
import app.moreader.ui.annotations.ExportViewModel
import app.moreader.ui.annotations.ItemNotes
import app.moreader.ui.comic.ComicRoute
import app.moreader.ui.comic.ComicViewModel
import app.moreader.ui.common.LogoImage
import app.moreader.ui.common.MessageState
import app.moreader.ui.detail.WorkDetailScreen
import app.moreader.ui.detail.WorkDetailViewModel
import app.moreader.ui.downloads.DownloadPromptDialog
import app.moreader.ui.downloads.DownloadRequester
import app.moreader.ui.downloads.DownloadSettingsDialog
import app.moreader.ui.downloads.DownloadsActions
import app.moreader.ui.downloads.DownloadsScreen
import app.moreader.ui.downloads.DownloadsTopActions
import app.moreader.ui.downloads.DownloadsViewModel
import app.moreader.ui.downloads.FinishedDownloadsHost
import app.moreader.ui.downloads.NotificationPrompt
import app.moreader.ui.downloads.NotificationPromptDialog
import app.moreader.ui.downloads.TrackOpenBook
import app.moreader.ui.downloads.rememberNotificationPrompt
import app.moreader.ui.folders.FolderScreen
import app.moreader.ui.folders.FolderViewModel
import app.moreader.ui.folders.FoldersActions
import app.moreader.ui.folders.FoldersScreen
import app.moreader.ui.folders.FoldersViewModel
import app.moreader.ui.identify.IdentifyActions
import app.moreader.ui.identify.IdentifyScreen
import app.moreader.ui.identify.IdentifyViewModel
import app.moreader.ui.identify.forget
import app.moreader.ui.lang.LanguageServices
import app.moreader.ui.lang.LanguagesActions
import app.moreader.ui.lang.LanguagesScreen
import app.moreader.ui.lang.LanguagesViewModel
import app.moreader.ui.lang.LookupPanel
import app.moreader.ui.lang.LookupViewModel
import app.moreader.ui.library.LibraryContent
import app.moreader.ui.library.LibraryViewModel
import app.moreader.ui.onboarding.InviteActions
import app.moreader.ui.onboarding.InviteScreen
import app.moreader.ui.onboarding.InviteViewModel
import app.moreader.ui.onboarding.OnboardingActions
import app.moreader.ui.onboarding.OnboardingScreen
import app.moreader.ui.onboarding.OnboardingViewModel
import app.moreader.ui.phone.PhoneImportHost
import app.moreader.ui.phone.SignOutDialog
import app.moreader.ui.player.AudioBookmark
import app.moreader.ui.player.AudioBookmarks
import app.moreader.ui.player.MiniPlayer
import app.moreader.ui.player.PlayerActions
import app.moreader.ui.player.PlayerScreen
import app.moreader.ui.reader.ReaderScreen
import app.moreader.ui.reader.ReaderViewModel
import app.moreader.ui.series.SeriesDetailScreen
import app.moreader.ui.series.SeriesDetailViewModel
import app.moreader.ui.series.SeriesListScreen
import app.moreader.ui.series.SeriesListViewModel
import app.moreader.ui.settings.LibrariesScreen
import app.moreader.ui.settings.LibrariesViewModel
import coil3.ImageLoader
import coil3.SingletonImageLoader
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.launch

/** Loading, onboarding or the signed-in app, depending on the stored session. */
@Composable
fun AppRoot(container: AppContainer) {
    val state by container.sessions.state.collectAsStateWithLifecycle()
    val pendingInvite by container.pendingInvite.collectAsStateWithLifecycle()
    val inviteTaken = { container.pendingInvite.value = null }
    Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
        when (val current = state) {
            SessionState.Loading -> {
                Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    LogoImage(Modifier.height(120.dp))
                }
            }

            is SessionState.SignedOut -> {
                OnboardingRoute(container.sessions, current, pendingInvite, inviteTaken)
                // "Open with moreader" works signed out too: the book is copied, and there after signing in.
                PhoneImportHost(container.phoneImporter, onOpen = null)
            }

            is SessionState.SignedIn -> {
                val deps =
                    remember(current.session) {
                        val account = container.account(current.session)
                        SignedInDeps(
                            api = account.api,
                            playback = container.playback,
                            comicSettings = container.comicSettings,
                            pageImageLoader = container.pageImageLoader,
                            books = container.bookRepository(current.session),
                            readerPrefs = container.readerPrefs,
                            saveScope = container.appScope,
                            onUnauthorized = container.unauthorizedHandler(current.session),
                            account = account,
                            syncNow = { container.syncNow() },
                            downloadSettings = container.downloadSettings,
                            readAloud = container.readAloud,
                            languages = container.languages,
                            openBooks = container.openBooks,
                            phoneImporter = container.phoneImporter,
                            checkForUpdates = { container.updates.checkManually() },
                        )
                    }
                SignedInRoot(
                    session = current.session,
                    createRepository = { container.libraryRepository(current.session) },
                    onSignOut = { container.sessions.signOut() },
                    deps = deps,
                )
                if (pendingInvite != null) SignedInInviteNotice(onDismiss = inviteTaken)
            }
        }
    }
}

/** An invite link was opened while somebody is signed in: it cannot be used now. */
@Composable
fun SignedInInviteNotice(onDismiss: () -> Unit) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.invite_signed_in_title)) },
        text = { Text(stringResource(R.string.invite_signed_in_body)) },
        confirmButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.ok)) } },
    )
}

/**
 * Onboarding: the server and the login, or the invite flow (ADR 0021), which [pendingInvite] (a link
 * the app was opened with) starts with that link filled in.
 */
@Composable
fun OnboardingRoute(
    sessions: SessionManager,
    state: SessionState.SignedOut,
    pendingInvite: String? = null,
    onInviteTaken: () -> Unit = {},
) {
    // Null: not in the invite flow. Each time it is entered gets its own view model.
    var invite by rememberSaveable(state.since) { mutableStateOf<String?>(null) }
    var entries by rememberSaveable(state.since) { mutableIntStateOf(0) }
    val enter = { link: String ->
        entries += 1
        invite = link
    }
    LaunchedEffect(pendingInvite) {
        if (pendingInvite != null) {
            enter(pendingInvite)
            onInviteTaken()
        }
    }
    val link = invite
    if (link != null) {
        InviteRoute(sessions, key = "invite-${state.since}-$entries", link = link, onClose = { invite = null })
    } else {
        ServerAndLogin(sessions, state, onInvite = { enter("") })
    }
}

@Composable
private fun InviteRoute(
    sessions: SessionManager,
    key: String,
    link: String,
    onClose: () -> Unit,
) {
    val viewModel: InviteViewModel =
        viewModel(
            key = key,
            factory = viewModelFactory { initializer { InviteViewModel(sessions, defaultDeviceName(), link) } },
        )
    val ui by viewModel.state.collectAsStateWithLifecycle()
    InviteScreen(
        state = ui,
        actions =
            InviteActions(
                onLinkChange = viewModel::onLinkChange,
                onCheck = viewModel::check,
                onConfirmCleartext = viewModel::confirmCleartext,
                onDismissCleartext = viewModel::dismissCleartext,
                onBackToLink = viewModel::backToLink,
                onClose = onClose,
                onUsernameChange = viewModel::onUsernameChange,
                onPasswordChange = viewModel::onPasswordChange,
                onAgainChange = viewModel::onAgainChange,
                onDeviceNameChange = viewModel::onDeviceNameChange,
                onCreate = viewModel::create,
            ),
    )
}

@Composable
private fun ServerAndLogin(
    sessions: SessionManager,
    state: SessionState.SignedOut,
    onInvite: () -> Unit,
) {
    val viewModel: OnboardingViewModel =
        viewModel(
            // One per sign-out: nothing typed or checked before survives into the next onboarding.
            key = "onboarding-${state.since}",
            factory =
                viewModelFactory {
                    initializer {
                        OnboardingViewModel(
                            sessions = sessions,
                            defaultDeviceName = defaultDeviceName(),
                            lastServerUrl = state.lastServer?.url,
                            sessionEnded = state.sessionEnded,
                            serverNotNotified = state.serverNotNotified,
                        )
                    }
                },
        )
    val ui by viewModel.state.collectAsStateWithLifecycle()
    OnboardingScreen(
        state = ui,
        actions =
            OnboardingActions(
                onUrlChange = viewModel::onUrlChange,
                onCheckServer = viewModel::checkServer,
                onConfirmCleartext = viewModel::confirmCleartext,
                onDismissCleartext = viewModel::dismissCleartext,
                onContinue = viewModel::continueToLogin,
                onBack = viewModel::backToServer,
                onUsernameChange = viewModel::onUsernameChange,
                onPasswordChange = viewModel::onPasswordChange,
                onDeviceNameChange = viewModel::onDeviceNameChange,
                onLogin = viewModel::login,
                onInvite = onInvite,
            ),
    )
}

/** The phone model ("Pixel 8"), which is what the server lists under the session. */
fun defaultDeviceName(): String {
    val model = Build.MODEL?.trim().orEmpty()
    val maker = Build.MANUFACTURER?.trim().orEmpty()
    return when {
        model.isEmpty() -> "Android"
        maker.isEmpty() || model.startsWith(maker, ignoreCase = true) -> model
        else -> "${maker.replaceFirstChar { it.uppercase() }} $model"
    }
}

private const val STARTUP_CLEANUP_DELAY_MS = 3_000L
private const val ROUTE_LIBRARY = "library"
private const val ROUTE_SERIES = "series"
private const val ROUTE_FOLDERS = "folders"
private const val ROUTE_FOLDER = "folder/{id}"
private const val ROUTE_DOWNLOADS = "downloads"
private const val ROUTE_SERIES_DETAIL = "series/{id}"
private const val ROUTE_WORK = "work/{id}"
private const val ROUTE_BOOK = "book/{id}"
private const val ROUTE_IDENTIFY = "identify/{id}"
private const val ROUTE_PLAYER = "player"
private const val ROUTE_LANGUAGES = "languages"
private const val ROUTE_LIBRARIES = "settings/libraries"
private const val ROUTE_READER = "reader/{itemId}"
private const val ROUTE_READ_BOOK = "read-book/{itemId}/{kind}?title={title}"

private fun readBookRoute(
    item: WorkItem,
    title: String,
) = "read-book/${item.id}/${item.kind.wire}?title=${android.net.Uri.encode(title)}"

/** What the signed-in app needs besides the library: the API, the player, the readers' settings, books and image loader. */
class SignedInDeps(
    val api: MoreaderApi,
    val playback: PlaybackPort,
    val comicSettings: ComicSettingsStore,
    val pageImageLoader: ImageLoader,
    /** The books of this server, downloaded with the app's one HTTP client (ADR 0013). */
    val books: BookRepository,
    /** The ebook reader's look, one set for every book on this device. */
    val readerPrefs: ReaderPrefsStore,
    /** Outlives the screens: saving the last page when the reader closes. */
    val saveScope: CoroutineScope,
    val onUnauthorized: () -> Unit,
    /** The account's offline services (Room mirrors, downloads, sync); null in tests that need none of them. */
    val account: AccountServices? = null,
    /** Pulls the server's changes now (pull to refresh); returns when it is done. */
    val syncNow: suspend () -> Unit = {},
    /** The downloads settings (Wi-Fi only, limit, comic width). */
    val downloadSettings: DownloadSettingsStore? = null,
    /** Reading aloud and the dictionaries and translation (ADR 0020); null in tests that need none. */
    val readAloud: ReadAloud? = null,
    val languages: LanguageServices? = null,
    /** What the readers have open: its download is not removed under it. */
    val openBooks: OpenBooks? = null,
    /** Copies books from the phone into the app (ADR 0024); null in tests that add none. */
    val phoneImporter: PhoneImporter? = null,
    /** "Check for updates" in the account menu; null in tests that need none. */
    val checkForUpdates: (() -> Unit)? = null,
)

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SignedInRoot(
    session: ActiveSession,
    createRepository: () -> LibraryRepository,
    onSignOut: suspend () -> Unit,
    deps: SignedInDeps,
) {
    val libraryViewModel: LibraryViewModel =
        viewModel(
            // One per sign-in: a cached list from before a sign-out must not come back with the next login.
            key = "library-${session.serverId}-${session.user.id}-${session.signedInAt}",
            factory =
                viewModelFactory {
                    initializer { LibraryViewModel(createRepository(), deps.account?.hidden, deps.syncNow, deps.account?.libraries) }
                },
        )
    val seriesRepository = remember(deps) { SeriesRepository(deps.api, deps.onUnauthorized) }
    val seriesListViewModel: SeriesListViewModel =
        viewModel(
            key = "series-list-${session.serverId}-${session.user.id}-${session.signedInAt}",
            factory = viewModelFactory { initializer { SeriesListViewModel(seriesRepository) } },
        )
    val windowSize = currentWindowAdaptiveInfoV2().windowSizeClass
    // List and detail side by side from 840 dp wide (large tablets, unfolded foldables).
    val twoPane = windowSize.isWidthAtLeastBreakpoint(WindowSizeClass.WIDTH_DP_EXPANDED_LOWER_BOUND)
    val navController = rememberNavController()
    val scope = rememberCoroutineScope()
    val player by deps.playback.state.collectAsStateWithLifecycle()
    val backStack by navController.currentBackStackEntryAsState()
    val route = backStack?.destination?.route
    val showTabs = route == ROUTE_LIBRARY || route == ROUTE_SERIES || route == ROUTE_FOLDERS || route == ROUTE_DOWNLOADS
    val fullScreen = route == ROUTE_PLAYER || route == ROUTE_READER || route == ROUTE_READ_BOOK
    val showMini = player.active && !fullScreen
    val askNotifications = rememberNotificationPermissionRequest()
    // Asked once, before the first download; every screen that can start one goes through it.
    val notificationPrompt = rememberNotificationPrompt()
    NotificationPromptDialog(notificationPrompt)

    // What was to be removed when closed, and the app was killed first. The readers that come back hold theirs first.
    LaunchedEffect(deps.account) {
        val account = deps.account ?: return@LaunchedEffect
        delay(STARTUP_CLEANUP_DELAY_MS)
        account.downloads.removePending()
        account.phoneBooks?.removePending()
    }

    // A new choice of libraries reached the server: what it listed before is stale.
    val librariesSent by remember(deps) { deps.account?.libraries?.sent ?: flowOf(0) }.collectAsStateWithLifecycle(0)
    LaunchedEffect(librariesSent) {
        if (librariesSent > 0) {
            libraryViewModel.refreshContinue()
            seriesListViewModel.reload()
        }
    }

    fun openWork(id: Long) {
        libraryViewModel.select(id)
        if (!twoPane) navController.navigate("work/$id") { launchSingleTop = true }
    }

    fun listen(itemId: Long) {
        askNotifications()
        deps.playback.open(itemId, play = true)
        navController.navigate(ROUTE_PLAYER) { launchSingleTop = true }
    }

    fun readComic(itemId: Long) = navController.navigate("reader/$itemId") { launchSingleTop = true }

    /** Read: a comic opens the page reader, an ebook the Readium / foliate reader (which needs the title for its bar). */
    fun read(
        item: WorkItem,
        title: String,
    ) {
        when {
            item.kind == ItemKind.Comic -> readComic(item.id)
            item.kind.toBookFormat() != null -> navController.navigate(readBookRoute(item, title)) { launchSingleTop = true }
        }
    }

    /** A book from the phone (ADR 0024), or the server book it was linked to. */
    fun openLocal(
        itemId: Long,
        kind: String,
        title: String,
    ) {
        val itemKind = ItemKind.entries.firstOrNull { it.wire == kind } ?: ItemKind.Unknown
        when {
            itemKind == ItemKind.Audio -> {
                listen(itemId)
            }

            itemKind == ItemKind.Comic -> {
                readComic(itemId)
            }

            itemKind.toBookFormat() != null -> {
                navController.navigate("read-book/$itemId/$kind?title=${android.net.Uri.encode(title)}") { launchSingleTop = true }
            }
        }
    }

    var signingOut by rememberSaveable { mutableStateOf(false) }
    if (signingOut) {
        SignOutDialog(
            books = deps.account?.phoneBooks,
            onSignOut = { removePhoneBooks ->
                scope.launch {
                    if (removePhoneBooks) {
                        if (player.itemId?.let(PhoneIds::isPhone) == true) deps.playback.close()
                        deps.account?.phoneBooks?.deleteAll()
                    }
                    onSignOut()
                }
            },
            onDismiss = { signingOut = false },
        )
    }
    deps.phoneImporter?.let { PhoneImportHost(it, onOpen = ::openLocal) }
    // "Download settings", from the account menu and the gear of the Downloads tab.
    var downloadSettings by rememberSaveable { mutableStateOf(false) }
    val settingsAccount = deps.account?.takeIf { deps.downloadSettings != null }
    if (downloadSettings && settingsAccount != null) {
        DownloadSettingsDialog(settingsAccount, deps.downloadSettings!!) { downloadSettings = false }
    }

    fun openVolume(volume: SeriesVolume) {
        if (volume.isComic && volume.readable) readComic(volume.itemId!!) else navController.navigate("book/${volume.workId}")
    }

    Column(Modifier.fillMaxSize()) {
        Box(Modifier.weight(1f).then(if (showMini || showTabs) Modifier.consumeWindowInsets(WindowInsets.navigationBars) else Modifier)) {
            NavHost(navController, startDestination = ROUTE_LIBRARY) {
                composable(ROUTE_LIBRARY) {
                    LibraryScaffold(
                        session = session,
                        viewModel = libraryViewModel,
                        twoPane = twoPane,
                        onOpenWork = ::openWork,
                        onSignOut = { signingOut = true },
                        onOpenLanguages =
                            if (deps.languages == null) {
                                null
                            } else {
                                { navController.navigate(ROUTE_LANGUAGES) { launchSingleTop = true } }
                            },
                        onOpenLibraries =
                            if (deps.account == null) {
                                null
                            } else {
                                { navController.navigate(ROUTE_LIBRARIES) { launchSingleTop = true } }
                            },
                        onCheckUpdates = deps.checkForUpdates,
                        onDownloadSettings =
                            if (deps.account != null && deps.downloadSettings != null) {
                                { downloadSettings = true }
                            } else {
                                null
                            },
                        detailPane = { id ->
                            if (id == null) {
                                MessageState(stringResource(R.string.select_book), null)
                            } else {
                                WorkDetailRoute(
                                    session,
                                    notificationPrompt,
                                    deps.account,
                                    libraryViewModel,
                                    id,
                                    onBack = null,
                                    onListen = ::listen,
                                    onRead = ::read,
                                    onOpenSeries = { navController.navigate("series/$it") },
                                    onOpenFolder = { navController.navigate("folder/$it") },
                                    onIdentify = { navController.navigate("identify/$it") { launchSingleTop = true } },
                                )
                            }
                        },
                    )
                }
                composable(ROUTE_SERIES) {
                    val state by seriesListViewModel.state.collectAsStateWithLifecycle()
                    Scaffold(
                        containerColor = MaterialTheme.colorScheme.background,
                        topBar = { TopAppBar(title = { Text(stringResource(R.string.tab_series)) }) },
                    ) { padding ->
                        SeriesListScreen(
                            state = state,
                            onQueryChange = seriesListViewModel::onQueryChange,
                            onOpen = { navController.navigate("series/$it") },
                            onLoadMore = seriesListViewModel::loadMore,
                            onRetry = seriesListViewModel::retry,
                            modifier = Modifier.padding(padding),
                        )
                    }
                }
                composable(ROUTE_SERIES_DETAIL, arguments = listOf(navArgument("id") { type = NavType.LongType })) { entry ->
                    val id = entry.arguments?.getLong("id") ?: return@composable
                    val viewModel: SeriesDetailViewModel =
                        viewModel(
                            key = "series-${session.serverId}-${session.signedInAt}-$id",
                            factory = viewModelFactory {
                                initializer {
                                    SeriesDetailViewModel(
                                        seriesRepository,
                                        id,
                                        deps.account?.downloads,
                                        deps.account?.libraries?.observeExcludedWorkIds() ?: flowOf(emptySet()),
                                    )
                                }
                            },
                        )
                    val state by viewModel.state.collectAsStateWithLifecycle()
                    val prompt by viewModel.downloadPrompt.collectAsStateWithLifecycle()
                    SeriesDetailScreen(
                        state = state,
                        onBack = { navController.popBackStack() },
                        onRetry = viewModel::refresh,
                        onOpenVolume = ::openVolume,
                        onDownloadAll =
                            if (viewModel.canDownload) {
                                { notificationPrompt.start(viewModel::downloadAll) }
                            } else {
                                null
                            },
                    )
                    DownloadPromptDialog(prompt, onConfirm = viewModel::confirmDownload, onDismiss = viewModel::dismissDownload)
                }
                composable(ROUTE_WORK, arguments = listOf(navArgument("id") { type = NavType.LongType })) { entry ->
                    val id = entry.arguments?.getLong("id") ?: return@composable
                    if (twoPane) {
                        // Rotated or unfolded while a detail was open: show it in the pane of the library.
                        LaunchedEffect(id) {
                            libraryViewModel.select(id)
                            navController.popBackStack(ROUTE_LIBRARY, inclusive = false)
                        }
                    } else {
                        WorkDetailRoute(
                            session,
                            notificationPrompt,
                            deps.account,
                            libraryViewModel,
                            id,
                            onBack = { navController.popBackStack() },
                            onListen = ::listen,
                            onRead = ::read,
                            onOpenSeries = { navController.navigate("series/$it") },
                            onOpenFolder = { navController.navigate("folder/$it") },
                            onIdentify = { navController.navigate("identify/$it") { launchSingleTop = true } },
                        )
                    }
                }
                composable(ROUTE_BOOK, arguments = listOf(navArgument("id") { type = NavType.LongType })) { entry ->
                    // A book opened from a series: always full screen, whatever the window size.
                    val id = entry.arguments?.getLong("id") ?: return@composable
                    WorkDetailRoute(
                        session,
                        notificationPrompt,
                        deps.account,
                        libraryViewModel,
                        id,
                        onBack = { navController.popBackStack() },
                        onListen = ::listen,
                        onRead = ::read,
                        onOpenSeries = { navController.navigate("series/$it") },
                        onOpenFolder = { navController.navigate("folder/$it") },
                        onIdentify = { navController.navigate("identify/$it") { launchSingleTop = true } },
                    )
                }
                composable(ROUTE_IDENTIFY, arguments = listOf(navArgument("id") { type = NavType.LongType })) { entry ->
                    val id = entry.arguments?.getLong("id") ?: return@composable
                    IdentifyRoute(libraryViewModel.repository, id, onBack = { navController.popBackStack() })
                }
                composable(ROUTE_FOLDERS) {
                    val account = deps.account
                    if (account != null) {
                        val viewModel: FoldersViewModel =
                            viewModel(
                                key = "folders-${session.serverId}-${session.user.id}-${session.signedInAt}",
                                factory = viewModelFactory { initializer { FoldersViewModel(account.folders) } },
                            )
                        val state by viewModel.state.collectAsStateWithLifecycle()
                        FoldersScreen(
                            state = state,
                            actions =
                                FoldersActions(
                                    onOpen = { navController.navigate("folder/$it") },
                                    onCreate = viewModel::create,
                                    onRename = viewModel::rename,
                                    onMove = viewModel::move,
                                    onDelete = viewModel::delete,
                                    onDismissMessage = viewModel::dismissMessage,
                                ),
                        )
                    }
                }
                composable(ROUTE_FOLDER, arguments = listOf(navArgument("id") { type = NavType.LongType })) { entry ->
                    val id = entry.arguments?.getLong("id") ?: return@composable
                    val account = deps.account ?: return@composable
                    val viewModel: FolderViewModel =
                        viewModel(
                            key = "folder-${session.serverId}-${session.signedInAt}-$id",
                            factory =
                                viewModelFactory {
                                    initializer {
                                        FolderViewModel(
                                            account.folders,
                                            id,
                                            DownloadRequester(account.downloads, deps.saveScope),
                                        )
                                    }
                                },
                        )
                    val state by viewModel.state.collectAsStateWithLifecycle()
                    val prompt by (
                        viewModel.downloads?.prompt ?: kotlinx.coroutines.flow.MutableStateFlow(
                            null,
                        )
                    ).collectAsStateWithLifecycle()
                    FolderScreen(
                        state = state,
                        onBack = { navController.popBackStack() },
                        onOpenWork = { navController.navigate("book/$it") },
                        onRemove = viewModel::remove,
                        onMove = viewModel::move,
                        onDownloadAll = { notificationPrompt.start(viewModel::downloadAll) },
                    )
                    DownloadPromptDialog(
                        prompt,
                        onConfirm = { viewModel.downloads?.confirm() },
                        onDismiss = { viewModel.downloads?.dismiss() },
                    )
                }
                composable(ROUTE_DOWNLOADS) {
                    val account = deps.account
                    if (account != null && deps.downloadSettings != null) {
                        val viewModel: DownloadsViewModel =
                            viewModel(
                                key = "downloads-${session.serverId}-${session.user.id}-${session.signedInAt}",
                                factory =
                                    viewModelFactory {
                                        initializer {
                                            DownloadsViewModel(
                                                account.downloads,
                                                deps.downloadSettings!!,
                                                account.phoneBooks,
                                                account.finished,
                                                account.phoneLinker,
                                            )
                                        }
                                    },
                            )
                        val state by viewModel.state.collectAsStateWithLifecycle()
                        Scaffold(
                            containerColor = MaterialTheme.colorScheme.background,
                            topBar = {
                                TopAppBar(
                                    title = { Text(stringResource(R.string.tab_downloads)) },
                                    actions = {
                                        DownloadsTopActions(
                                            state,
                                            deps.phoneImporter,
                                            onSettings = { downloadSettings = true },
                                            onCheck = viewModel::check,
                                            onRemoveFinished = viewModel::removeFinished,
                                            onRemoveAll = viewModel::deleteAll,
                                        )
                                    },
                                )
                            },
                        ) { padding ->
                            DownloadsScreen(
                                state = state,
                                coverUrl = { row ->
                                    val local =
                                        if (PhoneIds.isPhone(row.itemId)) {
                                            account.phoneBooks?.coverFile(row.itemId)
                                        } else {
                                            account.downloads.coverFile(row.itemId)
                                        }
                                    local?.let {
                                        android.net.Uri
                                            .fromFile(it)
                                            .toString()
                                    }
                                        ?: row.coverPath?.let { account.api.resolve(it, mapOf("size" to "thumb")).toString() }
                                },
                                actions =
                                    DownloadsActions(
                                        onDelete = viewModel::delete,
                                        onRetry = viewModel::retry,
                                        onOpen = {
                                            if (PhoneIds.isPhone(it.itemId)) {
                                                openLocal(it.itemId, it.kind, it.title)
                                            } else {
                                                navController.navigate("book/${it.workId}")
                                            }
                                        },
                                        onSort = viewModel::setSort,
                                        onPhoneFinished = viewModel::setPhoneBookFinished,
                                        onLookUp = viewModel::lookUp,
                                        onDismissLinkResult = viewModel::dismissLinkResult,
                                        onDismissCheck = viewModel::dismissCheck,
                                        onOpenSettings = { downloadSettings = true },
                                    ),
                                modifier = Modifier.padding(padding),
                            )
                        }
                    }
                }
                composable(ROUTE_PLAYER) {
                    PlayerRoute(session, deps, player, onClose = { navController.popBackStack() })
                }
                composable(ROUTE_LIBRARIES) {
                    val account = deps.account ?: return@composable
                    LibrariesRoute(session, deps, account, onBack = { navController.popBackStack() })
                }
                composable(ROUTE_LANGUAGES) {
                    val languages = deps.languages ?: return@composable
                    LanguagesRoute(session, deps, languages, onBack = { navController.popBackStack() })
                }
                composable(
                    ROUTE_READ_BOOK,
                    arguments =
                        listOf(
                            navArgument("itemId") { type = NavType.LongType },
                            navArgument("kind") { type = NavType.StringType },
                            navArgument("title") {
                                type = NavType.StringType
                                defaultValue = ""
                            },
                        ),
                ) { entry ->
                    val itemId = entry.arguments?.getLong("itemId") ?: return@composable
                    val kind = ItemKind.entries.firstOrNull { it.wire == entry.arguments?.getString("kind") } ?: ItemKind.Unknown
                    val title = entry.arguments?.getString("title").orEmpty()
                    val viewModel: ReaderViewModel =
                        viewModel(
                            key = "book-${session.serverId}-${session.signedInAt}-$itemId",
                            factory = viewModelFactory {
                                initializer {
                                    ReaderViewModel(
                                        deps.books,
                                        itemId,
                                        kind,
                                        title,
                                        deps.readerPrefs,
                                        deps.saveScope,
                                        onLeave = { key -> (deps.readAloud as? ReadAloudController)?.stopIf(key) },
                                    )
                                }
                            },
                        )
                    TrackOpenBook(deps.openBooks, itemId)
                    BookReaderRoute(session, deps, viewModel, itemId, onExit = { navController.popBackStack() })
                }
                composable(ROUTE_READER, arguments = listOf(navArgument("itemId") { type = NavType.LongType })) { entry ->
                    val itemId = entry.arguments?.getLong("itemId") ?: return@composable
                    val viewModel: ComicViewModel =
                        viewModel(
                            key = "comic-${session.serverId}-${session.signedInAt}-$itemId",
                            factory =
                                viewModelFactory {
                                    initializer {
                                        ComicViewModel(
                                            deps.api,
                                            seriesRepository,
                                            deps.comicSettings,
                                            deps.saveScope,
                                            itemId,
                                            progress = deps.account?.progress,
                                            downloads = deps.account?.local,
                                            bookmarkStore = deps.account?.bookmarks,
                                        )
                                    }
                                },
                        )
                    TrackOpenBook(deps.openBooks, itemId)
                    ComicRoute(
                        viewModel = viewModel,
                        imageLoader = deps.pageImageLoader,
                        onExit = { navController.popBackStack() },
                        onOpenNext = { next ->
                            navController.navigate("reader/${next.itemId}") { popUpTo("reader/$itemId") { inclusive = true } }
                        },
                    )
                }
            }
            deps.account?.let { FinishedDownloadsHost(it.finished, Modifier.align(Alignment.BottomCenter)) }
        }
        if (showMini) {
            MiniPlayer(
                state = player,
                onToggle = deps.playback::toggle,
                onOpen = { navController.navigate(ROUTE_PLAYER) { launchSingleTop = true } },
                onClose = deps.playback::close,
                onRetry = { player.itemId?.let { deps.playback.open(it, play = true) } },
                modifier = if (showTabs) Modifier else Modifier.windowInsetsPadding(WindowInsets.navigationBars),
            )
        }
        if (showTabs) {
            NavigationBar {
                TabItem(R.string.tab_library, Icons.AutoMirrored.Filled.List, selected = route == ROUTE_LIBRARY) {
                    navController.navigate(ROUTE_LIBRARY) {
                        popUpTo(ROUTE_LIBRARY) { inclusive = false }
                        launchSingleTop = true
                    }
                }
                TabItem(R.string.tab_series, Icons.Filled.Menu, selected = route == ROUTE_SERIES) {
                    navController.navigate(ROUTE_SERIES) {
                        popUpTo(ROUTE_LIBRARY) { inclusive = false }
                        launchSingleTop = true
                    }
                }
                if (deps.account != null) {
                    TabItem(R.string.tab_folders, Icons.Filled.Star, selected = route == ROUTE_FOLDERS) {
                        navController.navigate(ROUTE_FOLDERS) {
                            popUpTo(ROUTE_LIBRARY) { inclusive = false }
                            launchSingleTop = true
                        }
                    }
                    TabItem(R.string.tab_downloads, Icons.Filled.Done, selected = route == ROUTE_DOWNLOADS) {
                        navController.navigate(ROUTE_DOWNLOADS) {
                            popUpTo(ROUTE_LIBRARY) { inclusive = false }
                            launchSingleTop = true
                        }
                    }
                }
            }
        }
    }
}

/** The ebook reader with its highlights, the popup over a selection, reading aloud and the export. */
@Composable
private fun BookReaderRoute(
    session: ActiveSession,
    deps: SignedInDeps,
    viewModel: ReaderViewModel,
    itemId: Long,
    onExit: () -> Unit,
) {
    val account = deps.account
    val export = exportViewModel(session, account, itemId)
    val exporting by export.state.collectAsStateWithLifecycle()
    val tooLong = stringResource(R.string.mark_refused_text)
    val tooLarge = stringResource(R.string.mark_refused_locator)
    val tooMany = stringResource(R.string.mark_refused_count)
    val notes =
        remember(account, itemId) {
            account?.let {
                ItemNotes(it.annotations, itemId, onExport = { export.export(itemId) }) { reason ->
                    when (reason) {
                        MarkRefusal.TextTooLong -> tooLong
                        MarkRefusal.LocatorTooLarge -> tooLarge
                        MarkRefusal.TooMany -> tooMany
                    }
                }
            }
        }
    val lookup: LookupViewModel? =
        deps.languages?.let { languages ->
            viewModel(
                key = "lookup-${session.serverId}-${session.signedInAt}-$itemId",
                factory = viewModelFactory { initializer { LookupViewModel(languages) } },
            )
        }
    // What other devices marked since the last pull.
    LaunchedEffect(itemId) { deps.syncNow() }
    ReaderScreen(
        viewModel,
        onExit = onExit,
        notes = notes,
        lookup = lookup?.let { model -> { text, language -> LookupPanel(model, text, language) } },
        readAloud = deps.readAloud,
    )
    ExportDialog(exporting, export::dismiss)
}

@Composable
private fun exportViewModel(
    session: ActiveSession,
    account: AccountServices?,
    itemId: Long?,
): ExportViewModel =
    viewModel(
        key = "export-${session.serverId}-${session.signedInAt}-$itemId",
        factory = viewModelFactory { initializer { ExportViewModel(account?.exporter) } },
    )

/** The full player with the bookmarks of the book that is loaded. */
@Composable
private fun PlayerRoute(
    session: ActiveSession,
    deps: SignedInDeps,
    player: PlayerUiState,
    onClose: () -> Unit,
) {
    val account = deps.account
    val itemId = player.itemId
    val scope = rememberCoroutineScope()
    val export = exportViewModel(session, account, itemId)
    val exporting by export.state.collectAsStateWithLifecycle()
    val marks by
        remember(account, itemId) {
            if (account != null && itemId != null) account.annotations.observe(itemId) else flowOf(emptyList())
        }.collectAsStateWithLifecycle(emptyList())
    LaunchedEffect(itemId) { if (itemId != null) deps.syncNow() }
    val bookmarks =
        if (account == null || itemId == null) {
            null
        } else {
            AudioBookmarks(
                items =
                    marks
                        .filterNot { it.isHighlight }
                        .mapNotNull { mark -> mark.audioSeconds?.let { AudioBookmark(mark.id, it, mark.note) } }
                        .sortedBy { it.positionS },
                onAdd = { at, note ->
                    scope.launch { account.annotations.audioBookmark(itemId, at, deps.playback.fileIdAt(at), note) }
                },
                onOpen = deps.playback::seekTo,
                onEdit = { id, note -> scope.launch { account.annotations.edit(id, null, note) } },
                onDelete = { id -> scope.launch { account.annotations.remove(id) } },
                onExport = { export.export(itemId) },
            )
        }
    PlayerScreen(state = player, actions = playerActions(deps.playback, onClose), bookmarks = bookmarks)
    ExportDialog(exporting, export::dismiss)
}

@Composable
private fun LibrariesRoute(
    session: ActiveSession,
    deps: SignedInDeps,
    account: AccountServices,
    onBack: () -> Unit,
) {
    val viewModel: LibrariesViewModel =
        viewModel(
            key = "libraries-${session.serverId}-${session.user.id}-${session.signedInAt}",
            factory =
                viewModelFactory {
                    initializer {
                        LibrariesViewModel(
                            account.libraries,
                            waiting = {
                                account.db
                                    .outbox()
                                    .all(session.serverId, session.user.id)
                                    .any { it.kind == OutboxKinds.LIBRARIES_PUT }
                            },
                            deps.onUnauthorized,
                        )
                    }
                },
        )
    val state by viewModel.state.collectAsStateWithLifecycle()
    LibrariesScreen(state, onBack, viewModel::toggle)
}

@Composable
private fun LanguagesRoute(
    session: ActiveSession,
    deps: SignedInDeps,
    languages: LanguageServices,
    onBack: () -> Unit,
) {
    val viewModel: LanguagesViewModel =
        viewModel(
            key = "languages-${session.serverId}-${session.user.id}-${session.signedInAt}",
            factory =
                viewModelFactory {
                    initializer {
                        LanguagesViewModel(
                            deps.api,
                            languages.dictionaries,
                            languages.downloads,
                            languages.translator,
                            languages.prefs,
                            deps.onUnauthorized,
                        )
                    }
                },
        )
    val state by viewModel.state.collectAsStateWithLifecycle()
    LanguagesScreen(
        state,
        LanguagesActions(
            onBack = onBack,
            onRetry = viewModel::refresh,
            onTarget = viewModel::setTarget,
            onDownloadDictionary = viewModel::downloadDictionary,
            onDeleteDictionary = viewModel::deleteDictionary,
            onDownloadModel = viewModel::downloadModel,
            onDeleteModel = viewModel::deleteModel,
        ),
    )
}

@Composable
private fun RowScope.TabItem(
    @StringRes label: Int,
    icon: ImageVector,
    selected: Boolean,
    onClick: () -> Unit,
) {
    NavigationBarItem(
        selected = selected,
        onClick = onClick,
        icon = { Icon(icon, contentDescription = null) },
        label = { Text(stringResource(label)) },
        modifier = Modifier.testTag("tab-$label"),
    )
}

private fun playerActions(
    playback: PlaybackPort,
    onClose: () -> Unit,
) = PlayerActions(
    onClose = onClose,
    onToggle = playback::toggle,
    onSeek = playback::seekTo,
    onSkipBack = playback::skipBack,
    onSkipForward = playback::skipForward,
    onPreviousChapter = playback::previousChapter,
    onNextChapter = playback::nextChapter,
    onGoToChapter = playback::goToChapter,
    onSpeed = playback::setSpeed,
    onSleep = { if (it == null) playback.cancelSleep() else playback.startSleep(it) },
    onSkipSeconds = playback::setSkipSeconds,
    onAcceptServerPosition = playback::acceptServerPosition,
    onDismissServerPosition = playback::dismissServerPosition,
    onRetry = {
        playback.state.value.itemId
            ?.let { playback.open(it, play = true) }
    },
)

/** Android 13+ asks before a notification may show: once the first audiobook starts. Playback works without it. */
@Composable
private fun rememberNotificationPermissionRequest(): () -> Unit {
    val context = LocalContext.current
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) {}
    return {
        if (Build.VERSION.SDK_INT >= 33 &&
            ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) {
            launcher.launch(Manifest.permission.POST_NOTIFICATIONS)
        }
    }
}

@Composable
private fun WorkDetailRoute(
    session: ActiveSession,
    notificationPrompt: NotificationPrompt,
    account: AccountServices?,
    library: LibraryViewModel,
    workId: Long,
    onBack: (() -> Unit)?,
    onListen: (Long) -> Unit,
    onRead: (WorkItem, title: String) -> Unit,
    onOpenSeries: (Long) -> Unit,
    onOpenFolder: (Long) -> Unit,
    onIdentify: (Long) -> Unit,
) {
    val viewModel: WorkDetailViewModel =
        viewModel(
            key = "work-${session.serverId}-${session.signedInAt}-$workId",
            factory = viewModelFactory { initializer { WorkDetailViewModel(library.repository, workId, account) } },
        )
    val state by viewModel.state.collectAsStateWithLifecycle()
    val export = exportViewModel(session, account, null)
    val exporting by export.state.collectAsStateWithLifecycle()
    val uriHandler = LocalUriHandler.current
    val context = LocalContext.current
    val noBrowser = stringResource(R.string.detail_no_browser)
    WorkDetailScreen(
        state,
        personalActions =
            viewModel.actions?.let { actions ->
                actions.copy(
                    onDownload = { item -> notificationPrompt.start { actions.onDownload(item) } },
                    onExportNotes = export::export,
                )
            },
        onOpenInBrowser =
            if (session.user.role != Role.Admin) {
                null
            } else {
                {
                    try {
                        uriHandler.openUri(session.baseUrl.resolve("works/$workId").toString())
                    } catch (_: IllegalArgumentException) {
                        Toast.makeText(context, noBrowser, Toast.LENGTH_LONG).show()
                    }
                }
            },
        onOpenFolder = onOpenFolder,
        onIdentify = { onIdentify(workId) },
        onRetry = viewModel::refresh,
        onBack = onBack,
        onListen = onListen,
        onRead = { item ->
            onRead(
                item,
                state.work
                    ?.summary
                    ?.title
                    .orEmpty(),
            )
        },
        onOpenSeries = onOpenSeries,
    )
    ExportDialog(exporting, export::dismiss)
}

@Composable
private fun IdentifyRoute(
    repository: LibraryRepository,
    workId: Long,
    onBack: () -> Unit,
) {
    val context = LocalContext.current.applicationContext
    val viewModel: IdentifyViewModel =
        viewModel(
            key = "identify-$workId",
            factory =
                viewModelFactory {
                    initializer {
                        IdentifyViewModel(repository, workId) { urls -> SingletonImageLoader.get(context).forget(urls) }
                    }
                },
        )
    val state by viewModel.state.collectAsStateWithLifecycle()
    val done = state.done
    LaunchedEffect(done) { if (done) onBack() }
    IdentifyScreen(
        state,
        title = viewModel.title,
        author = viewModel.author,
        isbn = viewModel.isbn,
        actions =
            IdentifyActions(
                onTitle = { viewModel.title = it },
                onAuthor = { viewModel.author = it },
                onIsbn = { viewModel.isbn = it },
                onSearch = viewModel::search,
                onChoose = viewModel::choose,
                onApply = viewModel::apply,
                onAskNoMatch = viewModel::askNoMatch,
                onNoMatch = viewModel::noMatch,
                onDismiss = viewModel::dismiss,
            ),
        onBack = onBack,
    )
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun LibraryScaffold(
    session: ActiveSession,
    viewModel: LibraryViewModel,
    twoPane: Boolean,
    onOpenWork: (Long) -> Unit,
    onSignOut: () -> Unit,
    onOpenLanguages: (() -> Unit)?,
    onOpenLibraries: (() -> Unit)?,
    onCheckUpdates: (() -> Unit)?,
    onDownloadSettings: (() -> Unit)?,
    detailPane: @Composable (Long?) -> Unit,
) {
    val works = viewModel.works.collectAsLazyPagingItems()
    val continueItems by viewModel.continueItems.collectAsStateWithLifecycle()
    val query by viewModel.query.collectAsStateWithLifecycle()
    val kind by viewModel.kind.collectAsStateWithLifecycle()
    val offline by viewModel.offline.collectAsStateWithLifecycle()
    val selected by viewModel.selectedWork.collectAsStateWithLifecycle()
    val showHidden by viewModel.showHidden.collectAsStateWithLifecycle()
    val hiddenIds by viewModel.hiddenIds.collectAsStateWithLifecycle()
    var menuOpen by remember { mutableStateOf(false) }
    // No title bar: the account button sits at the end of the search row, so the grid gets that height.
    val accountButton: @Composable () -> Unit = {
        Box {
            IconButton(onClick = { menuOpen = true }) {
                AccountAvatar(
                    username = session.user.username,
                    description = stringResource(R.string.menu_account_of, session.user.username),
                )
            }
            DropdownMenu(expanded = menuOpen, onDismissRequest = { menuOpen = false }) {
                // Who and where, as a small label above the actions: not menu rows that look tappable.
                AccountMenuHeader(username = session.user.username, host = session.baseUrl.host)
                HorizontalDivider()
                if (onOpenLibraries != null) {
                    DropdownMenuItem(
                        text = { Text(stringResource(R.string.menu_libraries)) },
                        onClick = {
                            menuOpen = false
                            onOpenLibraries()
                        },
                    )
                }
                if (onOpenLanguages != null) {
                    DropdownMenuItem(
                        text = { Text(stringResource(R.string.menu_languages)) },
                        onClick = {
                            menuOpen = false
                            onOpenLanguages()
                        },
                    )
                }
                if (onDownloadSettings != null) {
                    DropdownMenuItem(
                        text = { Text(stringResource(R.string.downloads_settings)) },
                        onClick = {
                            menuOpen = false
                            onDownloadSettings()
                        },
                    )
                }
                if (onCheckUpdates != null) {
                    DropdownMenuItem(
                        text = { Text(stringResource(R.string.menu_check_updates)) },
                        onClick = {
                            menuOpen = false
                            onCheckUpdates()
                        },
                    )
                }
                DropdownMenuItem(
                    text = { Text(stringResource(R.string.menu_sign_out)) },
                    onClick = {
                        menuOpen = false
                        onSignOut()
                    },
                )
            }
        }
    }

    Scaffold(
        containerColor = MaterialTheme.colorScheme.background,
    ) { padding ->
        val library: @Composable (Modifier) -> Unit = { modifier ->
            LibraryContent(
                works = works,
                continueItems = continueItems,
                query = query,
                kind = kind,
                offline = offline,
                selectedWorkId = if (twoPane) selected else null,
                onQueryChange = viewModel::onQueryChange,
                onKindChange = viewModel::onKindChange,
                onRefresh = {
                    works.refresh()
                    viewModel.refreshContinue()
                    viewModel.sync()
                },
                onOpenWork = onOpenWork,
                modifier = modifier,
                minCellWidth = if (twoPane) 120 else 128,
                showHidden = showHidden,
                onShowHiddenChange = if (viewModel.hasHidden) viewModel::onShowHiddenChange else null,
                hiddenIds = hiddenIds,
                searchTrailing = accountButton,
            )
        }
        if (twoPane) {
            Row(Modifier.padding(padding).fillMaxSize()) {
                library(Modifier.weight(0.42f).fillMaxHeight())
                VerticalDivider()
                Box(Modifier.weight(0.58f).fillMaxHeight()) { detailPane(selected) }
            }
        } else {
            library(Modifier.padding(padding))
        }
    }
}

/** The signed-in user's initial in a filled circle: the account button of the library's top bar. */
@Composable
private fun AccountAvatar(
    username: String,
    description: String,
) {
    val initial = username
        .trim()
        .firstOrNull()
        ?.uppercaseChar()
        ?.toString() ?: "?"
    Box(
        contentAlignment = Alignment.Center,
        modifier =
            Modifier
                .size(32.dp)
                .clip(CircleShape)
                .background(MaterialTheme.colorScheme.primary)
                .semantics { contentDescription = description },
    ) {
        Text(
            text = initial,
            style = MaterialTheme.typography.titleSmall,
            color = MaterialTheme.colorScheme.onPrimary,
        )
    }
}

/** The account menu's header: the username and, smaller, the server it is signed in to. */
@Composable
private fun AccountMenuHeader(
    username: String,
    host: String,
) {
    Column(
        modifier =
            Modifier
                .widthIn(min = 200.dp)
                .padding(horizontal = 16.dp, vertical = 10.dp),
    ) {
        Text(text = username, style = MaterialTheme.typography.titleSmall)
        Text(
            text = host,
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}
