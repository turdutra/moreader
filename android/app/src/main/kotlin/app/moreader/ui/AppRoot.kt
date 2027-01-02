package app.moreader.ui

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import android.widget.Toast
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.annotation.StringRes
import androidx.compose.animation.AnimatedContentTransitionScope
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Menu
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Badge
import androidx.compose.material3.BadgedBox
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.VerticalDivider
import androidx.compose.material3.adaptive.currentWindowAdaptiveInfoV2
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.createSavedStateHandle
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import androidx.navigation.NavBackStackEntry
import androidx.navigation.NavHostController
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
import app.moreader.BuildConfig
import app.moreader.R
import app.moreader.audio.PlaybackPort
import app.moreader.audio.ReadAloudController
import app.moreader.comic.ComicSettingsStore
import app.moreader.crash.CrashLog
import app.moreader.crash.CrashReportsDialog
import app.moreader.data.account.SettingsChange
import app.moreader.data.api.ApiException
import app.moreader.data.api.ApiJson
import app.moreader.data.api.MoreaderApi
import app.moreader.data.download.DownloadSettingsStore
import app.moreader.data.download.DownloadState
import app.moreader.data.download.OpenBooks
import app.moreader.data.journal.ClipRefusal
import app.moreader.data.journal.ClipResult
import app.moreader.data.journal.Clipping
import app.moreader.data.journal.ClippingRepository
import app.moreader.data.journal.JournalBook
import app.moreader.data.journal.JournalNames
import app.moreader.data.journal.PageRect
import app.moreader.data.lang.LookupKind
import app.moreader.data.lang.canLookUp
import app.moreader.data.library.LibraryFilter
import app.moreader.data.library.ShelfLibrary
import app.moreader.data.model.ContinueItem
import app.moreader.data.model.ContinueOther
import app.moreader.data.model.ItemKind
import app.moreader.data.model.Role
import app.moreader.data.model.SeriesVolume
import app.moreader.data.model.WorkItem
import app.moreader.data.outbox.GivenUp
import app.moreader.data.phone.PhoneIds
import app.moreader.data.phone.PhoneImporter
import app.moreader.data.reading.ReadingTimer
import app.moreader.data.repo.ActiveSession
import app.moreader.data.repo.BookCache
import app.moreader.data.repo.BookRepository
import app.moreader.data.repo.LibraryRepository
import app.moreader.data.repo.SelectionRepository
import app.moreader.data.repo.SeriesCache
import app.moreader.data.repo.SeriesRepository
import app.moreader.data.repo.SessionManager
import app.moreader.data.repo.SessionState
import app.moreader.data.repo.toBookFormat
import app.moreader.data.sync.MarkRefusal
import app.moreader.feature.comic.ComicClips
import app.moreader.feature.comic.PageOutline
import app.moreader.feature.reader.SelectionLookup
import app.moreader.feature.reader.locator.BookPosition
import app.moreader.feature.reader.marks.ReaderClips
import app.moreader.feature.reader.prefs.ReaderPrefsStore
import app.moreader.feature.reader.speech.ReadAloud
import app.moreader.i18n.AppLanguage
import app.moreader.i18n.AppLocales
import app.moreader.marks.Steering
import app.moreader.marks.mark
import app.moreader.marks.markChange
import app.moreader.marks.markResumed
import app.moreader.marks.steer
import app.moreader.ui.annotations.ExportDialog
import app.moreader.ui.annotations.ExportViewModel
import app.moreader.ui.annotations.ItemNotes
import app.moreader.ui.clippings.ClippingPictures
import app.moreader.ui.clippings.ClippingSavedHost
import app.moreader.ui.clippings.CropOverlay
import app.moreader.ui.clippings.PageImages
import app.moreader.ui.clippings.PendingClip
import app.moreader.ui.clippings.PictureCache
import app.moreader.ui.clippings.refusalText
import app.moreader.ui.clippings.rememberSaveSheet
import app.moreader.ui.comic.ComicRoute
import app.moreader.ui.comic.ComicViewModel
import app.moreader.ui.common.GivenUpNotice
import app.moreader.ui.common.LocalLibraryTap
import app.moreader.ui.common.LocalOffline
import app.moreader.ui.common.LocalOnPhoneOnly
import app.moreader.ui.common.LocalSeriesOnPhoneOnly
import app.moreader.ui.common.LocalServerProblem
import app.moreader.ui.common.LocalShelved
import app.moreader.ui.common.LogoImage
import app.moreader.ui.common.MessageState
import app.moreader.ui.common.NoticeHost
import app.moreader.ui.common.OfflineLine
import app.moreader.ui.common.RestoredNotice
import app.moreader.ui.common.label
import app.moreader.ui.common.missingHere
import app.moreader.ui.common.shelfProblemText
import app.moreader.ui.detail.DeleteActions
import app.moreader.ui.detail.FollowVoiceActions
import app.moreader.ui.detail.FollowVoiceDialog
import app.moreader.ui.detail.FollowVoiceViewModel
import app.moreader.ui.detail.WorkDetailScreen
import app.moreader.ui.detail.WorkDetailViewModel
import app.moreader.ui.downloads.DownloadPromptDialog
import app.moreader.ui.downloads.DownloadRequester
import app.moreader.ui.downloads.DownloadsViewModel
import app.moreader.ui.downloads.FinishedDownloadsHost
import app.moreader.ui.downloads.NotificationPrompt
import app.moreader.ui.downloads.NotificationPromptDialog
import app.moreader.ui.downloads.PhoneBooksRoute
import app.moreader.ui.downloads.StorageRoute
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
import app.moreader.ui.journal.BookClippingsScreen
import app.moreader.ui.journal.ImportDialog
import app.moreader.ui.journal.ImportViewModel
import app.moreader.ui.journal.JournalActions
import app.moreader.ui.journal.JournalIcons
import app.moreader.ui.journal.JournalScreen
import app.moreader.ui.journal.JournalState
import app.moreader.ui.journal.JournalTarget
import app.moreader.ui.journal.JournalViewModel
import app.moreader.ui.journal.WordsActions
import app.moreader.ui.journal.WordsScreen
import app.moreader.ui.journal.WordsViewModel
import app.moreader.ui.lang.LanguageServices
import app.moreader.ui.lang.LanguagesActions
import app.moreader.ui.lang.LanguagesScreen
import app.moreader.ui.lang.LanguagesViewModel
import app.moreader.ui.lang.LookupPanel
import app.moreader.ui.lang.LookupViewModel
import app.moreader.ui.library.ActiveFilterLine
import app.moreader.ui.library.CardSelection
import app.moreader.ui.library.ContinueAheadEffect
import app.moreader.ui.library.FilterSheet
import app.moreader.ui.library.LibraryContent
import app.moreader.ui.library.LibraryHeading
import app.moreader.ui.library.LibrarySettingsScreen
import app.moreader.ui.library.LibraryTop
import app.moreader.ui.library.LibraryView
import app.moreader.ui.library.LibraryViewModel
import app.moreader.ui.library.LibraryViewStore
import app.moreader.ui.library.LocalBooksContent
import app.moreader.ui.library.OfflineBanner
import app.moreader.ui.library.Selection
import app.moreader.ui.library.SelectionDialogs
import app.moreader.ui.library.SelectionLine
import app.moreader.ui.library.SelectionMenu
import app.moreader.ui.library.SelectionSearch
import app.moreader.ui.library.SelectionSnackbar
import app.moreader.ui.library.SelectionViewModel
import app.moreader.ui.library.SeriesSortButton
import app.moreader.ui.library.SeriesWords
import app.moreader.ui.library.ShelfOrderList
import app.moreader.ui.library.ShelfSheetActions
import app.moreader.ui.library.SortButton
import app.moreader.ui.library.VolatileViewStore
import app.moreader.ui.menu.MenuActions
import app.moreader.ui.menu.MenuScreen
import app.moreader.ui.menu.MenuTags
import app.moreader.ui.onboarding.InviteActions
import app.moreader.ui.onboarding.InviteScreen
import app.moreader.ui.onboarding.InviteViewModel
import app.moreader.ui.onboarding.OnboardingActions
import app.moreader.ui.onboarding.OnboardingScreen
import app.moreader.ui.onboarding.OnboardingViewModel
import app.moreader.ui.phone.LocalPhoneCopies
import app.moreader.ui.phone.PhoneBookRoute
import app.moreader.ui.phone.PhoneImportHost
import app.moreader.ui.phone.SignOutDialog
import app.moreader.ui.phone.rememberBookPicker
import app.moreader.ui.player.AudioBookmark
import app.moreader.ui.player.AudioBookmarks
import app.moreader.ui.player.MiniPlayer
import app.moreader.ui.player.MomentActions
import app.moreader.ui.player.PlayerActions
import app.moreader.ui.player.PlayerScreen
import app.moreader.ui.reader.ComicLookingLine
import app.moreader.ui.reader.ReaderLoad
import app.moreader.ui.reader.ReaderScreen
import app.moreader.ui.reader.ReaderViewModel
import app.moreader.ui.reader.looked
import app.moreader.ui.reader.rememberOwnFonts
import app.moreader.ui.series.RepeatedPagesDialog
import app.moreader.ui.series.SeriesDetailScreen
import app.moreader.ui.series.SeriesDetailViewModel
import app.moreader.ui.series.SeriesListScreen
import app.moreader.ui.series.SeriesListViewModel
import app.moreader.ui.settings.LibrariesScreen
import app.moreader.ui.settings.LibrariesViewModel
import app.moreader.ui.setup.AppearanceDialog
import app.moreader.ui.setup.FirstLoginGate
import app.moreader.ui.setup.SetupActions
import app.moreader.ui.setup.SetupScreen
import app.moreader.ui.setup.SetupViewModel
import app.moreader.ui.similar.rememberSimilar
import app.moreader.ui.theme.AppearanceStore
import app.moreader.ui.trash.TrashScreen
import app.moreader.ui.trash.TrashViewModel
import coil3.ImageLoader
import coil3.SingletonImageLoader
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.jsonObject
import java.io.IOException
import kotlin.coroutines.cancellation.CancellationException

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

            SessionState.Unavailable -> {
                val scope = rememberCoroutineScope()
                MessageState(
                    title = stringResource(R.string.data_unavailable_title),
                    body = stringResource(R.string.data_unavailable_body),
                    actionLabel = stringResource(R.string.retry),
                    onAction = { scope.launch { container.sessions.restore() } },
                )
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
                            readingTimer = container::readingTimer,
                            saveScope = container.appScope,
                            onUnauthorized = container.unauthorizedHandler(current.session),
                            account = account,
                            syncNow = { container.syncNow() },
                            downloadSettings = container.downloadSettings,
                            readAloud = container.readAloud,
                            languages = container.languages,
                            openBooks = container.openBooks,
                            viewStore = container.viewStore,
                            pictureCache = container.pictureCache,
                            phoneImporter = container.phoneImporter,
                            appearance = container.appearance,
                            checkForUpdates = if (BuildConfig.UPDATES) ({ container.updates.checkManually() }) else null,
                            updateWaiting = container.updates.waiting,
                            crashes = container.crashes,
                        )
                    }
                val account = checkNotNull(deps.account)
                FirstLoginGate(
                    repository = account.settings,
                    login = current.session.signedInAt,
                    online = container.reachability.online,
                    setup = { SetupRoute(current.session, account, container) },
                ) {
                    SignedInRoot(
                        session = current.session,
                        createRepository = { container.libraryRepository(current.session) },
                        onSignOut = { container.sessions.signOut() },
                        deps = deps,
                    )
                }
                if (pendingInvite != null) SignedInInviteNotice(onDismiss = inviteTaken)
            }
        }
    }
}

/** The first-login setup (ADR 0025). */
@Composable
private fun SetupRoute(
    session: ActiveSession,
    account: AccountServices,
    container: AppContainer,
) {
    val context = LocalContext.current
    val languages = container.languages
    val viewModel: SetupViewModel =
        viewModel(
            key = "setup-${session.serverId}-${session.user.id}-${session.signedInAt}",
            factory =
                viewModelFactory {
                    initializer {
                        SetupViewModel(
                            api = account.api,
                            settings = account.settings,
                            dictionaries = languages.dictionaries,
                            downloads = languages.downloads,
                            translator = languages.translator,
                            prefs = languages.prefs,
                            appearanceStore = container.appearance,
                            originalLanguage = AppLocales.current(context),
                            shownLanguage = shownLanguage(context),
                            onUnauthorized = container.unauthorizedHandler(session),
                        )
                    }
                },
        )
    val state by viewModel.state.collectAsStateWithLifecycle()
    SetupScreen(
        state,
        SetupActions(
            onLanguage = {
                viewModel.pickLanguage(it)
                AppLocales.set(context, it)
            },
            onAppearance = viewModel::pickAppearance,
            onTarget = viewModel::pickTarget,
            onDictionary = viewModel::toggleDictionary,
            onContinue = viewModel::finish,
            onSkip = { viewModel.skip { AppLocales.set(context, it) } },
        ),
    )
}

/** The language the screen is in: ours that matches the choice or, without one, the phone's. */
private fun shownLanguage(context: Context): AppLanguage {
    val choice = AppLocales.current(context)
    if (choice != AppLanguage.System) return choice
    val phone = context.resources.configuration.locales[0]
    return if (AppLanguage.of(phone.toLanguageTag()) == AppLanguage.Portuguese) AppLanguage.Portuguese else AppLanguage.English
}

@Composable
private fun NotOnPhoneDialog(
    onDetails: () -> Unit,
    onDismiss: () -> Unit,
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.not_on_phone)) },
        text = { Text(stringResource(R.string.not_on_phone_body)) },
        confirmButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.ok)) } },
        dismissButton = { TextButton(onClick = onDetails) { Text(stringResource(R.string.not_on_phone_details)) } },
    )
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
            factory = viewModelFactory { initializer { InviteViewModel(sessions, deviceName(), link) } },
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
                            deviceName = deviceName(),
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
                onLogin = viewModel::login,
                onInvite = onInvite,
            ),
    )
}

/** The phone model ("Pixel 8"), which is what the server lists under the session. */
fun deviceName(): String {
    val model = Build.MODEL?.trim().orEmpty()
    val maker = Build.MANUFACTURER?.trim().orEmpty()
    return when {
        model.isEmpty() -> "Android"
        maker.isEmpty() || model.startsWith(maker, ignoreCase = true) -> model
        else -> "${maker.replaceFirstChar { it.uppercase() }} $model"
    }
}

private const val STARTUP_CLEANUP_DELAY_MS = 3_000L

/** How long after a book was opened the marks of other devices are asked for. */
private const val MARKS_AFTER_MS = 1_500L

/** How long one screen fades into the next. */
private const val SCREEN_FADE_MS = 150

private const val ROUTE_LIBRARY = "library"
private const val ROUTE_FOLDER = "folder/{id}?filtered={filtered}"
private const val ROUTE_MENU = "menu"
private const val ROUTE_STORAGE = "storage"
private const val ROUTE_TRASH = "trash"

/** The books on this device, opened from "Downloads and storage". */
private const val ROUTE_DOWNLOADS = "downloads"
private const val ROUTE_LIBRARY_SETTINGS = "library-settings"
private const val ROUTE_JOURNAL = "journal"

/** The journal opened at an entry (from a book page). */
private const val ROUTE_JOURNAL_LINK = "journal-link?work={work}&edit={edit}"

/** One book's clippings (from the journal, a book page, a reader, the snackbar); work 0: the linked clipping's book. */
private const val ROUTE_CLIPPINGS = "book-clippings?work={work}&clip={clip}"

/** The "book" of a link that names none (a book from the phone has a negative id, so no small number will do). */
private const val ROUTE_SERIES_DETAIL = "series/{id}?filtered={filtered}"
private const val ROUTE_WORK = "work/{id}"
private const val ROUTE_BOOK = "book/{id}"
private const val ROUTE_IDENTIFY = "identify/{id}"
private const val ROUTE_PLAYER = "player"
private const val ROUTE_WORDS = "journal-words"
private const val ROUTE_LANGUAGES = "languages"
private const val ROUTE_LIBRARIES = "settings/libraries"

/** A place up to this second is of an earlier reading and does not count (the "Next" of the Continue row). */
private val sinceArgument =
    navArgument("since") {
        type = NavType.LongType
        defaultValue = 0L
    }
private const val ROUTE_READER = "reader/{itemId}?clip={clip}&look={look}&since={since}"
private const val ROUTE_READ_BOOK = "read-book/{itemId}/{kind}?title={title}&clip={clip}&look={look}&at={at}&since={since}"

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
    /** [AppContainer.readingTimer]. */
    val readingTimer: (itemId: Long, kind: String) -> ReadingTimer? = { _, _ -> null },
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
    /** Which view of the Library comes back after a restart. */
    val viewStore: LibraryViewStore = VolatileViewStore(),
    /** The clipping pictures of the Journal, bounded, for the whole app. */
    val pictureCache: PictureCache = PictureCache(),
    /** Copies books from the phone into the app (ADR 0024); null in tests that add none. */
    val phoneImporter: PhoneImporter? = null,
    /** Light or dark; null in tests that need none. */
    val appearance: AppearanceStore? = null,
    /** "Check for updates" on the Menu tab; null in tests that need none. */
    val checkForUpdates: (() -> Unit)? = null,
    /** An app update is waiting to be installed. */
    val updateWaiting: Flow<String?> = flowOf(null),
    /** The crash reports kept on this phone; null in tests that need none. */
    val crashes: CrashLog? = null,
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
                    initializer {
                        LibraryViewModel(
                            createRepository(),
                            deps.account?.hidden,
                            deps.syncNow,
                            deps.account?.libraries,
                            deps.viewStore,
                            deps.account?.localBooks,
                            deps.account?.filters,
                            "${session.serverId}:${session.user.id}",
                            deps.account?.let { ShelfLibrary(it.folders, it.db, it.api, session.serverId, session.user.id) },
                        )
                    }
                },
        )
    val reachability = libraryViewModel.repository.reachability
    val seriesRepository =
        remember(deps) {
            val cache = deps.account?.let { SeriesCache(it.db.journal(), session.serverId) }
            SeriesRepository(
                deps.api,
                cache,
                reachability,
                dates = {
                    deps.account
                        ?.db
                        ?.library()
                        ?.seriesDates(session.serverId)
                        ?.associate { it.seriesId to (it.addedAt to it.lastReadAt) }
                        .orEmpty()
                },
                fromBooks = { id ->
                    id.takeIf { libraryViewModel.entries.value == true }?.let { libraryViewModel.repository.storedSeries(it) }
                },
                onUnauthorized = deps.onUnauthorized,
            )
        }
    val seriesListViewModel: SeriesListViewModel =
        viewModel(
            key = "series-list-${session.serverId}-${session.user.id}-${session.signedInAt}",
            factory = viewModelFactory { initializer { SeriesListViewModel(seriesRepository, started = false) } },
        )
    val foldersViewModel: FoldersViewModel? =
        deps.account?.let { account ->
            viewModel(
                key = "folders-${session.serverId}-${session.user.id}-${session.signedInAt}",
                factory = viewModelFactory { initializer { FoldersViewModel(account.folders) } },
            )
        }
    val journalTab: JournalViewModel? =
        deps.account?.let { account ->
            viewModel(
                key = "journal-${session.serverId}-${session.user.id}-${session.signedInAt}",
                factory = viewModelFactory { initializer { journalViewModel(deps, account, createSavedStateHandle()) } },
            )
        }
    // "Downloads and storage" and the books it lists; null in tests without an account.
    val downloadsViewModel: DownloadsViewModel? =
        deps.account?.let { account ->
            deps.downloadSettings?.let { settings ->
                viewModel(
                    key = "downloads-${session.serverId}-${session.user.id}-${session.signedInAt}",
                    factory =
                        viewModelFactory {
                            initializer {
                                DownloadsViewModel(
                                    account.downloads,
                                    settings,
                                    account.phoneBooks,
                                    account.finished,
                                    account.phoneLinker,
                                )
                            }
                        },
                )
            }
        }
    // The dot of the Menu tab: a download has failed or an app update is waiting.
    val failed by remember(deps) {
        deps.account
            ?.downloads
            ?.observeAll()
            ?.map { rows -> rows.any { it.state == DownloadState.FAILED } } ?: flowOf(false)
    }.collectAsStateWithLifecycle(false)
    val updateWaiting by deps.updateWaiting.collectAsStateWithLifecycle(null)
    // Selecting many books and series (ADR 0028).
    val selectionViewModel: SelectionViewModel? =
        deps.account?.let { account ->
            viewModel(
                key = "selection-${session.serverId}-${session.user.id}-${session.signedInAt}",
                factory =
                    viewModelFactory {
                        initializer {
                            SelectionViewModel(
                                SelectionRepository(
                                    deps.api,
                                    libraryViewModel.repository,
                                    seriesRepository,
                                    account.hidden,
                                    account.libraries,
                                    account.localBooks,
                                    deps.onUnauthorized,
                                ),
                                account.hidden,
                                account.folders,
                                createSavedStateHandle(),
                                serverSeriesLoads = seriesListViewModel.serverLoads,
                                onChanged = {
                                    libraryViewModel.listChanged()
                                    seriesListViewModel.reload()
                                },
                                downloads = DownloadRequester(account.downloads, deps.saveScope),
                            )
                        }
                    },
            )
        }
    val windowSize = currentWindowAdaptiveInfoV2().windowSizeClass
    // List and detail side by side from 840 dp wide (large tablets, unfolded foldables).
    val twoPane = windowSize.isWidthAtLeastBreakpoint(WindowSizeClass.WIDTH_DP_EXPANDED_LOWER_BOUND)
    val navController = rememberNavController()
    val scope = rememberCoroutineScope()
    // Only whether there is a book: the player's state changes twice a second while it plays, and what is read here
    // recomposes the whole app.
    val player = deps.playback.state.collectAsStateWithLifecycle()
    val playerActive by remember(player) { derivedStateOf { player.value.active } }
    val backStack by navController.currentBackStackEntryAsState()
    val route = backStack?.destination?.route
    markChange({ "screen" }) { route }
    markResumed({ "screen.settled $route" }) { backStack?.lifecycle }
    LaunchedEffect(route) {
        if (route != null) withContext(Dispatchers.IO) { deps.crashes?.visited(route) }
    }
    val showTabs = route in TABS
    val fullScreen = route == ROUTE_PLAYER || route == ROUTE_READER || route == ROUTE_READ_BOOK
    val showMini = playerActive && !fullScreen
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

    // Not over a book or the player: it can wait until the user is back at a tab.
    deps.account?.takeIf { showTabs }?.let { account ->
        GivenUpNotice(remember(account) { GivenUp(account.db.journal()) }, account.session.serverId)
        account.lost?.let { RestoredNotice(it) }
    }

    // Leaving the Library ends the selection.
    LaunchedEffect(route) {
        if (route != null && route != ROUTE_LIBRARY) selectionViewModel?.clear()
    }

    // The decoded pages (up to 15% of the heap) are only for a comic that is open; the disk keeps their files.
    LaunchedEffect(route) {
        if (route != null && route != ROUTE_READER) deps.pageImageLoader.memoryCache?.clear()
    }

    ContinueAheadEffect(deps.account?.ahead, shown = route == ROUTE_LIBRARY, libraryViewModel)

    // A batch of hidden or unhidden books reached the server: the lists it gave before are stale.
    val hiddenSent by remember(deps) { deps.account?.hidden?.sent ?: MutableStateFlow(0) }.collectAsStateWithLifecycle()
    LaunchedEffect(hiddenSent) {
        if (hiddenSent > 0) {
            libraryViewModel.refreshContinue()
            seriesListViewModel.reload()
        }
    }

    // What was read here has reached the server: Continue shows it once the user is back at the Library.
    val placesSaved by remember(deps) { deps.account?.progress?.saved ?: MutableStateFlow(0) }.collectAsStateWithLifecycle()
    var placesShown by remember(deps) { mutableIntStateOf(placesSaved) }
    LaunchedEffect(placesSaved, route) {
        if (route == ROUTE_LIBRARY && placesSaved != placesShown) {
            placesShown = placesSaved
            libraryViewModel.refreshContinue()
        }
    }

    // A new choice of libraries reached the server: what it listed before is stale.
    val librariesSent by remember(deps) { deps.account?.libraries?.sent ?: flowOf(0) }.collectAsStateWithLifecycle(0)
    LaunchedEffect(librariesSent) {
        if (librariesSent > 0) {
            libraryViewModel.refreshContinue()
            seriesListViewModel.reload()
        }
    }

    val offline by libraryViewModel.offline.collectAsStateWithLifecycle()
    val onPhoneOnly by libraryViewModel.onPhoneOnly.collectAsStateWithLifecycle()
    val copies by libraryViewModel.copies.collectAsStateWithLifecycle()
    val seriesOnPhoneOnly by libraryViewModel.seriesOnPhoneOnly.collectAsStateWithLifecycle()
    // Tapping a book that is not stored here says why at once, with its page one tap further.
    var notHere by remember { mutableStateOf<(() -> Unit)?>(null) }

    fun ifHere(
        workId: Long,
        open: () -> Unit,
    ) {
        if (missingHere(onPhoneOnly, workId)) notHere = open else open()
    }
    notHere?.let { details ->
        NotOnPhoneDialog(
            onDetails = {
                notHere = null
                details()
            },
            onDismiss = { notHere = null },
        )
    }

    fun showWork(id: Long) {
        libraryViewModel.select(id)
        if (!twoPane) navController.navigate("work/$id") { launchSingleTop = true }
    }

    fun openWork(id: Long) = ifHere(id) { showWork(id) }

    /** A book of a "Similar books" or "For you" row, on its own page over the one it was tapped on. */
    fun openSimilar(id: Long) = ifHere(id) { navController.navigate("book/$id") }

    fun listen(
        itemId: Long,
        fromStart: Boolean = false,
    ) {
        askNotifications()
        if (fromStart) deps.playback.playFrom(itemId, 0.0) else deps.playback.open(itemId, play = true)
        navController.navigate(ROUTE_PLAYER) { launchSingleTop = true }
    }

    fun readComic(
        itemId: Long,
        look: Boolean = false,
        since: Long = 0,
    ) {
        mark { "open.tap item=$itemId kind=comic" }
        navController.navigate("reader/$itemId?look=$look&since=$since") { launchSingleTop = true }
    }

    /** "Just look" (ADR 0039): the reader opens and nothing is kept. */
    fun look(
        item: WorkItem,
        title: String,
    ) {
        if (item.kind == ItemKind.Comic) {
            readComic(item.id, look = true)
        } else if (item.kind.toBookFormat() != null) {
            navController.navigate("read-book/${item.id}/${item.kind.wire}?title=${android.net.Uri.encode(title)}&look=true") {
                launchSingleTop = true
            }
        }
    }

    /** Read: a comic opens the page reader, an ebook the Readium / foliate reader (which needs the title for its bar). */
    fun read(
        item: WorkItem,
        title: String,
    ) {
        when {
            item.kind == ItemKind.Comic -> {
                readComic(item.id)
            }

            item.kind.toBookFormat() != null -> {
                mark { "open.tap item=${item.id} kind=${item.kind.wire}" }
                navController.navigate(readBookRoute(item, title)) { launchSingleTop = true }
            }
        }
    }

    fun openJournal(
        workId: Long,
        edit: Boolean,
    ) = navController.navigate("journal-link?work=$workId&edit=$edit") { launchSingleTop = true }

    fun openClippings(
        workId: Long? = null,
        clipping: String? = null,
    ) {
        navController.navigate("book-clippings?work=${workId ?: 0L}&clip=${clipping.orEmpty()}") { launchSingleTop = true }
    }

    /** A genre tapped on a book page: the Library's books, filtered by it. */
    fun filterByGenre(slug: String) {
        libraryViewModel.showGenre(slug)
        navController.popBackStack(ROUTE_LIBRARY, inclusive = false)
    }

    /** A clipping: the reader at the exact spot, or the moment playing. Back returns to where this was tapped. */
    fun openClipping(
        clipping: Clipping,
        title: String,
    ) {
        val itemId = clipping.itemId ?: return
        when (val kind = clipping.itemKind ?: return) {
            ItemKind.Audio -> {
                askNotifications()
                deps.playback.open(itemId, play = true, startAtS = clipping.positionS, spanS = clipping.spanS)
                navController.navigate(ROUTE_PLAYER) { launchSingleTop = true }
            }

            ItemKind.Comic -> {
                navController.navigate("reader/$itemId?clip=${clipping.id}")
            }

            else -> {
                if (kind.toBookFormat() != null) {
                    navController.navigate("read-book/$itemId/${kind.wire}?title=${android.net.Uri.encode(title)}&clip=${clipping.id}")
                }
            }
        }
    }

    /** Straight to the reader or the player of a file; false when the app has none for its kind. */
    fun openItem(
        itemId: Long,
        itemKind: ItemKind,
        title: String,
        /** A place up to this second is of an earlier reading: the book is opened at its beginning. */
        since: Long = 0,
    ): Boolean {
        when {
            itemKind == ItemKind.Audio -> {
                listen(itemId, fromStart = since > 0)
            }

            itemKind == ItemKind.Comic -> {
                readComic(itemId, since = since)
            }

            itemKind.toBookFormat() != null -> {
                mark { "open.tap item=$itemId kind=${itemKind.wire}" }
                navController.navigate("read-book/$itemId/${itemKind.wire}?title=${android.net.Uri.encode(title)}&since=$since") {
                    launchSingleTop = true
                }
            }

            else -> {
                return false
            }
        }
        return true
    }

    /** A book from the phone (ADR 0024), or the server book it was linked to. */
    fun openLocal(
        itemId: Long,
        kind: String,
        title: String,
    ) {
        openItem(itemId, ItemKind.entries.firstOrNull { it.wire == kind } ?: ItemKind.Unknown, title)
    }

    // The test app is steered by tools/perf.py; in every other build this is nothing.
    steer {
        Steering(
            open = { itemId, kind -> openItem(itemId, ItemKind.entries.firstOrNull { it.wire == kind } ?: ItemKind.Unknown, "") },
            tab = { name -> navController.openTab(name) },
            back = { navController.back() },
            forget = { context, what ->
                withContext(Dispatchers.IO) {
                    if (what == "pages") {
                        deps.pageImageLoader.memoryCache?.clear()
                        deps.pageImageLoader.diskCache?.clear()
                    } else if (what == "books") {
                        BookCache.clear(context.cacheDir)
                    }
                }
            },
            items = { deps.account?.let { account -> withContext(Dispatchers.IO) { knownItems(account) } }.orEmpty() },
        )
    }

    /** The Continue row: where the user was, without the book's page in between. */
    fun continueReading(entry: ContinueItem) {
        if (missingHere(onPhoneOnly, entry.workId)) {
            notHere = { showWork(entry.workId) }
        } else if (!openItem(entry.itemId, entry.kind, entry.title, entry.since)) {
            showWork(entry.workId)
        }
    }

    /** The round button of its card: the other format of the same book. */
    fun continueOther(
        entry: ContinueItem,
        other: ContinueOther,
    ) = continueReading(entry.copy(itemId = other.itemId, kind = other.kind, next = false))

    // "… is in the trash": said after the page of the book is gone.
    val notices = remember { Channel<String>(Channel.BUFFERED) }
    val noticeFlow = remember(notices) { notices.receiveAsFlow() }

    var signingOut by rememberSaveable { mutableStateOf(false) }
    if (signingOut) {
        SignOutDialog(
            books = deps.account?.phoneBooks,
            onSignOut = { removePhoneBooks ->
                // Not in the screen's scope: a rotation between the two steps would leave the user signed in.
                deps.saveScope.launch(Dispatchers.Main.immediate) {
                    if (removePhoneBooks) {
                        if (deps.playback.state.value.itemId
                                ?.let(PhoneIds::isPhone) == true
                        ) {
                            deps.playback.close()
                        }
                        deps.account?.phoneBooks?.deleteAll()
                    }
                    onSignOut()
                }
            },
            onDismiss = { signingOut = false },
        )
    }
    deps.phoneImporter?.let { PhoneImportHost(it, onOpen = ::openLocal) }

    fun openVolume(volume: SeriesVolume) {
        if (missingHere(onPhoneOnly, volume.workId)) {
            notHere = { navController.navigate("book/${volume.workId}") }
        } else if (volume.isComic && volume.readable) {
            readComic(volume.itemId!!)
        } else {
            navController.navigate("book/${volume.workId}")
        }
    }

    val serverProblem by remember(reachability) {
        reachability?.problem ?: MutableStateFlow(null)
    }.collectAsStateWithLifecycle()
    val shelved by libraryViewModel.shelved.collectAsStateWithLifecycle()
    CompositionLocalProvider(
        LocalShelved provides shelved,
        LocalLibraryTap provides { tap ->
            libraryViewModel.show(tap)
            navController.popBackStack(ROUTE_LIBRARY, inclusive = false)
        },
        LocalOffline provides offline,
        LocalOnPhoneOnly provides onPhoneOnly,
        LocalSeriesOnPhoneOnly provides seriesOnPhoneOnly,
        LocalPhoneCopies provides copies,
        LocalServerProblem provides serverProblem,
    ) {
        Column(Modifier.fillMaxSize()) {
            val behindBar = showMini || showTabs
            val insets = if (behindBar) Modifier.consumeWindowInsets(WindowInsets.navigationBars) else Modifier
            Box(Modifier.weight(1f).then(insets)) {
                NavHost(
                    navController,
                    startDestination = ROUTE_LIBRARY,
                    // The library's own fade takes 700 ms, longer than it takes to open a book. ("Remove animations" of
                    // the phone makes it none.) A tab is just there, as a tab should be.
                    enterTransition = { if (betweenTabs()) EnterTransition.None else fadeIn(tween(SCREEN_FADE_MS)) },
                    exitTransition = { if (betweenTabs()) ExitTransition.None else fadeOut(tween(SCREEN_FADE_MS)) },
                ) {
                    composable(ROUTE_LIBRARY) {
                        // "+" in the top row of the Library.
                        val addBooks = deps.phoneImporter?.let { rememberBookPicker(it) }
                        LibraryScaffold(
                            viewModel = libraryViewModel,
                            onAddBooks = addBooks,
                            selectionViewModel = selectionViewModel,
                            notificationPrompt = notificationPrompt,
                            twoPane = twoPane,
                            onOpenWork = ::openWork,
                            onContinue = ::continueReading,
                            onContinueOther = ::continueOther,
                            onOpenSeries = { navController.navigate("series/$it?filtered=true") },
                            seriesView = { modifier, selection ->
                                SeriesLibraryView(
                                    libraryViewModel,
                                    seriesListViewModel,
                                    { navController.navigate("series/$it?filtered=true") },
                                    modifier,
                                    selection,
                                    selectionViewModel,
                                )
                            },
                            foldersView =
                                foldersViewModel?.let { folders ->
                                    { modifier ->
                                        FoldersLibraryView(
                                            libraryViewModel,
                                            folders,
                                            { navController.navigate("folder/$it?filtered=true") },
                                            modifier,
                                        )
                                    }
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
                                        onLook = ::look,
                                        onOpenSeries = { navController.navigate("series/$it") },
                                        onOpenFolder = { navController.navigate("folder/$it") },
                                        onIdentify = { navController.navigate("identify/$it") { launchSingleTop = true } },
                                        onJournal = ::openJournal,
                                        onClippings = { openClippings(workId = it) },
                                        onGenre = ::filterByGenre,
                                        onOpenSimilar = ::openWork,
                                        onNotice = { notices.trySend(it) },
                                    )
                                }
                            },
                        )
                    }
                    composable(ROUTE_SERIES_DETAIL, arguments = detailArguments) { entry ->
                        val id = entry.arguments?.getLong("id") ?: return@composable
                        // Opened from the Library: the filter goes along.
                        val filtered = entry.arguments?.getBoolean("filtered") == true
                        val viewModel: SeriesDetailViewModel =
                            viewModel(
                                key = "series-${session.serverId}-${session.signedInAt}-$id-$filtered",
                                factory = viewModelFactory {
                                    initializer {
                                        SeriesDetailViewModel(
                                            seriesRepository,
                                            id,
                                            deps.account?.downloads,
                                            deps.account?.libraries?.observeExcludedWorkIds() ?: flowOf(emptySet()),
                                            if (!filtered) {
                                                flowOf(null)
                                            } else if (libraryViewModel.entries.value == true) {
                                                libraryViewModel.matchingOfSeries(id)
                                            } else {
                                                libraryViewModel.matching.map { it?.ids }
                                            },
                                        ) { workId ->
                                            libraryViewModel.repository.refreshWork(workId)
                                            libraryViewModel.repository
                                                .observeWork(workId)
                                                .first()
                                                ?.canIdentify == true
                                        }
                                    }
                                },
                            )
                        LifecycleResumeEffect(viewModel) {
                            viewModel.onShown()
                            onPauseOrDispose {}
                        }
                        val state by viewModel.state.collectAsStateWithLifecycle()
                        val prompt by viewModel.downloadPrompt.collectAsStateWithLifecycle()
                        var repeatedPages by rememberSaveable(id) { mutableStateOf(false) }
                        if (repeatedPages) {
                            RepeatedPagesDialog(deps.api, id, deps.pageImageLoader, onDismiss = { repeatedPages = false })
                        }
                        SeriesDetailScreen(
                            state = state,
                            onBack = { navController.back() },
                            onRetry = viewModel::retry,
                            onOpenVolume = ::openVolume,
                            onGenre = ::filterByGenre,
                            similar = rememberSimilar(deps.account, seriesId = id),
                            onOpenSimilar = ::openSimilar,
                            onIdentify = { navController.navigate("identify/$it") { launchSingleTop = true } },
                            onRepeatedPages = { repeatedPages = true },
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
                                onBack = { navController.back() },
                                onListen = ::listen,
                                onRead = ::read,
                                onLook = ::look,
                                onOpenSeries = { navController.navigate("series/$it") },
                                onOpenFolder = { navController.navigate("folder/$it") },
                                onIdentify = { navController.navigate("identify/$it") { launchSingleTop = true } },
                                onJournal = ::openJournal,
                                onClippings = { openClippings(workId = it) },
                                onGenre = ::filterByGenre,
                                onOpenSimilar = ::openSimilar,
                                onNotice = { notices.trySend(it) },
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
                            onBack = { navController.back() },
                            onListen = ::listen,
                            onRead = ::read,
                            onLook = ::look,
                            onOpenSeries = { navController.navigate("series/$it") },
                            onOpenFolder = { navController.navigate("folder/$it") },
                            onIdentify = { navController.navigate("identify/$it") { launchSingleTop = true } },
                            onJournal = ::openJournal,
                            onClippings = { openClippings(workId = it) },
                            onGenre = ::filterByGenre,
                            onOpenSimilar = ::openSimilar,
                            onNotice = { notices.trySend(it) },
                        )
                    }
                    composable(ROUTE_IDENTIFY, arguments = listOf(navArgument("id") { type = NavType.LongType })) { entry ->
                        val id = entry.arguments?.getLong("id") ?: return@composable
                        IdentifyRoute(
                            libraryViewModel.repository,
                            id,
                            onIdentified = { series ->
                                // The suggestions came from the old match.
                                deps.account?.similarShown?.clear()
                                if (series) deps.saveScope.launch { libraryViewModel.repository.refreshVolumesBeside(id) }
                            },
                            onBack = { navController.back() },
                        )
                    }
                    composable(ROUTE_FOLDER, arguments = detailArguments) { entry ->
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
                        val filtered = entry.arguments?.getBoolean("filtered") == true
                        val matching by libraryViewModel.matching.collectAsStateWithLifecycle()
                        val left = matching?.ids.takeIf { filtered }
                        FolderScreen(
                            // The filter of the Folders view filters inside too.
                            state = if (left == null) state else state.copy(works = state.works.filter { it.id in left }),
                            onBack = { navController.back() },
                            onOpenWork = { id -> ifHere(id) { navController.navigate("book/$id") } },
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
                    composable(ROUTE_JOURNAL) {
                        val account = deps.account ?: return@composable
                        val viewModel = journalTab ?: return@composable
                        JournalRoute(
                            session,
                            deps,
                            account,
                            viewModel,
                            target = null,
                            onBack = null,
                            onOpenClipping = ::openClipping,
                            onOpenBook = { navController.navigate("book/$it") },
                            onOpenClippings = ::openClippings,
                            onOpenSimilar = ::openSimilar,
                            onWords = { navController.navigate(ROUTE_WORDS) { launchSingleTop = true } },
                        )
                    }
                    composable(ROUTE_WORDS) {
                        val account = deps.account ?: return@composable
                        WordsRoute(
                            session,
                            account,
                            onBack = { navController.back() },
                            onOpen = { itemId, kind, title, locator ->
                                navController.navigate(
                                    "read-book/$itemId/${kind.wire}?title=${android.net.Uri.encode(title)}" +
                                        "&at=${android.net.Uri.encode(locator)}",
                                )
                            },
                        )
                    }
                    composable(
                        ROUTE_JOURNAL_LINK,
                        arguments =
                            listOf(
                                navArgument("work") {
                                    type = NavType.LongType
                                    defaultValue = -1L
                                },
                                navArgument("edit") {
                                    type = NavType.BoolType
                                    defaultValue = false
                                },
                            ),
                    ) { entry ->
                        val account = deps.account ?: return@composable
                        val args = entry.arguments ?: return@composable
                        val viewModel: JournalViewModel =
                            viewModel(
                                key = "journal-link-${entry.id}",
                                factory = viewModelFactory { initializer { journalViewModel(deps, account, createSavedStateHandle()) } },
                            )
                        JournalRoute(
                            session,
                            deps,
                            account,
                            viewModel,
                            target =
                                JournalTarget(
                                    workId = args.getLong("work", -1L).takeIf { it >= 0 },
                                    edit = args.getBoolean("edit"),
                                ),
                            onBack = { navController.back() },
                            onOpenClipping = ::openClipping,
                            onOpenBook = { navController.navigate("book/$it") },
                            onOpenClippings = ::openClippings,
                            onOpenSimilar = ::openSimilar,
                        )
                    }
                    composable(
                        ROUTE_CLIPPINGS,
                        arguments =
                            listOf(
                                navArgument("work") {
                                    type = NavType.LongType
                                    defaultValue = 0L
                                },
                                navArgument("clip") {
                                    type = NavType.StringType
                                    defaultValue = ""
                                },
                                navArgument("look") {
                                    type = NavType.BoolType
                                    defaultValue = false
                                },
                            ),
                    ) { entry ->
                        val account = deps.account ?: return@composable
                        val args = entry.arguments ?: return@composable
                        val viewModel: JournalViewModel =
                            viewModel(
                                key = "book-clippings-${entry.id}",
                                factory = viewModelFactory { initializer { journalViewModel(deps, account, createSavedStateHandle()) } },
                            )
                        BookClippingsRoute(
                            deps,
                            account,
                            viewModel,
                            seriesRepository,
                            workId = args.getLong("work", 0L).takeIf { it != 0L },
                            clippingId = args.getString("clip").orEmpty().ifEmpty { null },
                            onBack = { navController.back() },
                            onOpenClipping = ::openClipping,
                            onOpenBook = { navController.navigate("book/$it") },
                        )
                    }
                    composable(ROUTE_MENU) {
                        val account = deps.account
                        var choosingAppearance by rememberSaveable { mutableStateOf(false) }
                        val appearance = deps.appearance
                        if (choosingAppearance && appearance != null) {
                            val current by appearance.state.collectAsStateWithLifecycle()
                            AppearanceDialog(
                                current = current,
                                onChoose = { chosen ->
                                    deps.saveScope.launch { deps.account?.settings?.save(SettingsChange(appearance = chosen.wire)) }
                                },
                                onDismiss = { choosingAppearance = false },
                            )
                        }
                        var showingCrashes by rememberSaveable { mutableStateOf(false) }
                        val crashes = deps.crashes
                        val crashCount = crashes?.count?.collectAsStateWithLifecycle()?.value ?: 0
                        if (showingCrashes && crashes != null) CrashReportsDialog(crashes, onDismiss = { showingCrashes = false })
                        val options by libraryViewModel.options.collectAsStateWithLifecycle()
                        val downloads = downloadsViewModel?.state?.collectAsStateWithLifecycle()?.value

                        fun go(route: String): () -> Unit = { navController.navigate(route) { launchSingleTop = true } }
                        MenuScreen(
                            username = session.user.username,
                            host = session.baseUrl.host,
                            downloads = downloads,
                            newVersion = updateWaiting,
                            actions =
                                MenuActions(
                                    onDownloads = downloadsViewModel?.let { go(ROUTE_STORAGE) },
                                    onLibrarySettings =
                                        if (account != null && options.newServer) go(ROUTE_LIBRARY_SETTINGS) else null,
                                    onLanguages = deps.languages?.let { go(ROUTE_LANGUAGES) },
                                    onLibraries = account?.let { go(ROUTE_LIBRARIES) },
                                    onAppearance =
                                        if (account == null || appearance == null) null else ({ choosingAppearance = true }),
                                    onCheckUpdates = deps.checkForUpdates,
                                    onCrashReports = if (crashCount > 0) ({ showingCrashes = true }) else null,
                                    onSignOut = { signingOut = true },
                                    onTrash = if (session.user.role == Role.Admin) go(ROUTE_TRASH) else null,
                                ),
                        )
                    }
                    composable(ROUTE_TRASH) {
                        TrashRoute(session, libraryViewModel, onBack = { navController.back() })
                    }
                    composable(ROUTE_STORAGE) {
                        val account = deps.account ?: return@composable
                        val viewModel = downloadsViewModel ?: return@composable
                        StorageRoute(
                            account,
                            viewModel,
                            onBack = { navController.back() },
                            onOpenBooks = { navController.navigate(ROUTE_DOWNLOADS) { launchSingleTop = true } },
                        )
                    }
                    composable(ROUTE_DOWNLOADS) {
                        val account = deps.account ?: return@composable
                        val viewModel = downloadsViewModel ?: return@composable
                        PhoneBooksRoute(
                            account,
                            viewModel,
                            onBack = { navController.back() },
                            onOpen = {
                                if (PhoneIds.isPhone(it.itemId)) {
                                    openLocal(it.itemId, it.kind, it.title)
                                } else {
                                    navController.navigate("book/${it.workId}")
                                }
                            },
                        )
                    }
                    composable(ROUTE_PLAYER) {
                        PlayerRoute(
                            session,
                            deps,
                            onClose = { navController.back() },
                            onShowClippings = { openClippings(workId = it) },
                        )
                    }
                    composable(ROUTE_LIBRARY_SETTINGS) {
                        val saved by libraryViewModel.savedFilter.collectAsStateWithLifecycle()
                        val defaultSort by libraryViewModel.defaultSort.collectAsStateWithLifecycle()
                        val options by libraryViewModel.options.collectAsStateWithLifecycle()
                        LaunchedEffect(Unit) { libraryViewModel.refreshOptions() }
                        LibrarySettingsScreen(
                            sort = defaultSort,
                            filter = saved,
                            options = options,
                            hasPhone = libraryViewModel.hasLocal,
                            canHide = libraryViewModel.hasHidden,
                            onSort = libraryViewModel::setDefaultSort,
                            onFilter = libraryViewModel::setDefaultFilter,
                            onBack = { navController.back() },
                        )
                    }
                    composable(ROUTE_LIBRARIES) {
                        val account = deps.account ?: return@composable
                        LibrariesRoute(session, deps, account, onBack = { navController.back() })
                    }
                    composable(ROUTE_LANGUAGES) {
                        val languages = deps.languages ?: return@composable
                        LanguagesRoute(session, deps, languages, onBack = { navController.back() })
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
                                navArgument("clip") {
                                    type = NavType.StringType
                                    defaultValue = ""
                                },
                                navArgument("look") {
                                    type = NavType.BoolType
                                    defaultValue = false
                                },
                                // A place to visit, as a clipping's: a looked-up word.
                                navArgument("at") {
                                    type = NavType.StringType
                                    defaultValue = ""
                                },
                                sinceArgument,
                            ),
                    ) { entry ->
                        val itemId = entry.arguments?.getLong("itemId") ?: return@composable
                        val kind = ItemKind.entries.firstOrNull { it.wire == entry.arguments?.getString("kind") } ?: ItemKind.Unknown
                        val title = entry.arguments?.getString("title").orEmpty()
                        val clip = entry.arguments?.getString("clip").orEmpty()
                        val look = entry.arguments?.getBoolean("look") == true
                        val since = entry.arguments?.getLong("since") ?: 0L
                        val at = entry.arguments?.getString("at").orEmpty()
                        val visit: (suspend () -> BookPosition?)? =
                            deps.account?.takeIf { clip.isNotEmpty() }?.let { account ->
                                suspend { account.clippings.get(clip)?.let(::spotOf) }
                            } ?: at.takeIf { it.isNotEmpty() }?.let { suspend { placeOf(it) } }
                        val viewModel: ReaderViewModel =
                            viewModel(
                                key = "book-${session.serverId}-${session.signedInAt}-$itemId-$clip-$look-${at.hashCode()}-$since",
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
                                            visit = visit,
                                            reading = deps.readingTimer(itemId, if (kind == ItemKind.Pdf) "pdf" else "epub"),
                                            aloud = deps.readAloud?.state,
                                            look = look,
                                            since = since,
                                            inStep = deps.account?.inStep,
                                            voiceSource = deps.account?.voice,
                                            player = deps.playback,
                                            handle = createSavedStateHandle(),
                                        )
                                    }
                                },
                            )
                        TrackOpenBook(deps.openBooks, itemId)
                        BookReaderRoute(
                            session,
                            deps,
                            viewModel,
                            itemId,
                            kind,
                            clip.ifEmpty { null },
                            onExit = { navController.back() },
                            onShowClippings = { openClippings(workId = it) },
                        )
                    }
                    composable(
                        ROUTE_READER,
                        arguments =
                            listOf(
                                navArgument("itemId") { type = NavType.LongType },
                                navArgument("clip") {
                                    type = NavType.StringType
                                    defaultValue = ""
                                },
                                navArgument("look") {
                                    type = NavType.BoolType
                                    defaultValue = false
                                },
                                sinceArgument,
                            ),
                    ) { entry ->
                        val itemId = entry.arguments?.getLong("itemId") ?: return@composable
                        val clip = entry.arguments?.getString("clip").orEmpty()
                        val look = entry.arguments?.getBoolean("look") == true
                        val since = entry.arguments?.getLong("since") ?: 0L
                        val visit: (suspend () -> Int?)? =
                            deps.account?.takeIf { clip.isNotEmpty() }?.let { account ->
                                {
                                    account.clippings
                                        .get(clip)
                                        ?.pageIndex
                                        ?.plus(1)
                                }
                            }
                        val viewModel: ComicViewModel =
                            viewModel(
                                key = "comic-${session.serverId}-${session.signedInAt}-$itemId-$clip-$look-$since",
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
                                                known = libraryViewModel.repository,
                                                bookmarkStore = deps.account?.bookmarks,
                                                visit = visit,
                                                reading = deps.readingTimer(itemId, "comic"),
                                                prefsStore = deps.readerPrefs,
                                                nextVolume = deps.account?.nextVolume,
                                                look = look,
                                                since = since,
                                                handle = createSavedStateHandle(),
                                            )
                                        }
                                    },
                            )
                        TrackOpenBook(deps.openBooks, itemId)
                        val returnPage by viewModel.returnPage.collectAsStateWithLifecycle()
                        val looking by viewModel.looking.collectAsStateWithLifecycle()
                        ComicClipping(
                            deps,
                            itemId,
                            clip.ifEmpty { null },
                            onShowList = { openClippings(workId = it) },
                            returnPage = returnPage,
                            onReturn = viewModel::endVisit,
                        ) { clips ->
                            ComicRoute(
                                viewModel = viewModel,
                                imageLoader = deps.pageImageLoader,
                                onExit = { navController.back() },
                                onOpenNext = { next ->
                                    // Who only looks goes on looking, as on the web.
                                    navController.navigate("reader/${next.itemId}?look=$looking") {
                                        popUpTo(ROUTE_READER) { inclusive = true }
                                    }
                                },
                                clips = clips,
                            )
                            if (looking) ComicLookingLine(viewModel::keepPlace)
                        }
                    }
                }
                NoticeHost(noticeFlow, Modifier.align(Alignment.BottomCenter))
                deps.account?.let {
                    FinishedDownloadsHost(it.finished, Modifier.align(Alignment.BottomCenter))
                    ClippingSavedHost(
                        it.clippings.saved,
                        onView = { id -> openClippings(clipping = id) },
                        modifier = Modifier.align(Alignment.BottomCenter),
                    )
                }
            }
            if (showMini) {
                MiniPlayerRoute(
                    deps.playback,
                    onOpen = { navController.navigate(ROUTE_PLAYER) { launchSingleTop = true } },
                    modifier = if (showTabs) Modifier else Modifier.windowInsetsPadding(WindowInsets.navigationBars),
                )
            }
            if (showTabs) {
                NavigationBar {
                    TabItem(R.string.tab_library, JournalIcons.Stack, selected = route == ROUTE_LIBRARY) {
                        navController.openTab(ROUTE_LIBRARY)
                    }
                    if (deps.account != null) {
                        TabItem(R.string.tab_journal, JournalIcons.Journal, selected = route == ROUTE_JOURNAL) {
                            navController.openTab(ROUTE_JOURNAL)
                        }
                    }
                    TabItem(R.string.tab_menu, Icons.Filled.Menu, selected = route == ROUTE_MENU, dot = failed || updateWaiting != null) {
                        navController.openTab(ROUTE_MENU)
                    }
                }
            }
        }
    }
}

private val TABS = setOf(ROUTE_LIBRARY, ROUTE_JOURNAL, ROUTE_MENU)

private fun AnimatedContentTransitionScope<NavBackStackEntry>.betweenTabs() =
    initialState.destination.route in TABS && targetState.destination.route in TABS

/** A series or folder, with the chip of the Library view it was opened from, which filters inside it too. */
private val detailArguments =
    listOf(
        navArgument("id") { type = NavType.LongType },
        navArgument("filtered") {
            type = NavType.BoolType
            defaultValue = false
        },
    )

/** For tools/perf.py: the items whose books were opened on this phone, by id. */
private fun knownItems(account: AccountServices): List<String> =
    account.db.openHelper.readableDatabase
        .query("SELECT id, kind, pages FROM items WHERE serverId = ? ORDER BY id", arrayOf(account.session.serverId))
        .use { rows ->
            buildList { while (rows.moveToNext()) add("${rows.getLong(0)} kind=${rows.getString(1)} pages=${rows.getInt(2)}") }
        }

/**
 * One step back, never past the Library: a page can be tapped while it fades out, and a second tap on its arrow would take the
 * Library away too and leave an empty screen.
 */
private fun NavHostController.back() {
    if (previousBackStackEntry != null) popBackStack()
}

/** A tab keeps what was on it for when the user comes back. */
private fun NavHostController.openTab(route: String) {
    mark { "tab.tap $route" }
    navigate(route) {
        popUpTo(ROUTE_LIBRARY) {
            inclusive = false
            saveState = true
        }
        launchSingleTop = true
        restoreState = true
    }
}

/** Where a clipping is in a book, for the reader to open at. */
private fun spotOf(clipping: Clipping): BookPosition? =
    when (clipping.itemKind) {
        ItemKind.Pdf -> {
            clipping.pageIndex?.let { BookPosition(href = BookPosition.PDF_HREF, type = BookPosition.PDF_TYPE, position = it + 1) }
        }

        else -> {
            BookPosition.fromJson(clipping.locator)
        }
    }

private fun journalViewModel(
    deps: SignedInDeps,
    account: AccountServices,
    saved: SavedStateHandle,
) = JournalViewModel(
    saved = saved,
    repository = account.journal,
    shelf = account.shelf,
    clippings = account.clippings,
    syncNow = deps.syncNow,
    bookOf = { id ->
        account.db.library().work(account.session.serverId, id)?.let {
            JournalBook(id, it.title, JournalNames.read(JournalNames.fromContributors(it.contributorsJson)))
        }
    },
)

@Composable
private fun JournalRoute(
    session: ActiveSession,
    deps: SignedInDeps,
    account: AccountServices,
    viewModel: JournalViewModel,
    target: JournalTarget?,
    onBack: (() -> Unit)?,
    onOpenClipping: (Clipping, title: String) -> Unit,
    onOpenBook: (Long) -> Unit,
    onOpenClippings: (workId: Long, clipping: String?) -> Unit,
    onOpenSimilar: (Long) -> Unit,
    onWords: (() -> Unit)? = null,
) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    val hasWords by remember(account) { account.words.available }.collectAsStateWithLifecycle(false)
    val exporting by viewModel.export.collectAsStateWithLifecycle()
    val unlisted by viewModel.unlisted.collectAsStateWithLifecycle()
    val pictures = rememberClippingPictures(deps, account)
    LaunchedEffect(viewModel) { viewModel.refresh() }
    val importer: ImportViewModel =
        viewModel(
            key = "import-${account.session.serverId}",
            factory = viewModelFactory { initializer { ImportViewModel(account.api, viewModel::refresh) } },
        )
    var importing by rememberSaveable { mutableStateOf(false) }
    Scaffold(containerColor = MaterialTheme.colorScheme.background) { padding ->
        Column(Modifier.padding(padding)) {
            OfflineLine()
            JournalScreen(
                state = state,
                actions =
                    journalActions(viewModel, state, onOpenClipping)
                        .copy(
                            onOpenBook = onOpenBook,
                            onOpenClippings = onOpenClippings,
                            onWords = onWords?.takeIf { hasWords },
                            onImport = {
                                importer.open()
                                importing = true
                            },
                        ),
                target = target,
                loadImage = pictures::load,
                onBack = onBack,
                unlistedBook = unlisted,
                forYou = rememberSimilar(account),
                onOpenForYou = onOpenSimilar,
            )
        }
    }
    ExportDialog(exporting, viewModel::dismissExport)
    if (importing) {
        val state by importer.state.collectAsStateWithLifecycle()
        ImportDialog(importer, state, onDismiss = {
            importing = false
            importer.close()
        })
    }
}

@Composable
private fun WordsRoute(
    session: ActiveSession,
    account: AccountServices,
    onBack: () -> Unit,
    onOpen: (itemId: Long, kind: ItemKind, title: String, locator: String) -> Unit,
) {
    val viewModel: WordsViewModel =
        viewModel(
            key = "words-${session.serverId}-${session.user.id}-${session.signedInAt}",
            factory = viewModelFactory { initializer { WordsViewModel(account.words) } },
        )
    val state by viewModel.state.collectAsStateWithLifecycle()
    val exporting by viewModel.export.collectAsStateWithLifecycle()
    var mime by remember { mutableStateOf("text/csv") }
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    val unknown = stringResource(R.string.words_book_gone)
    Scaffold(containerColor = MaterialTheme.colorScheme.background) { padding ->
        Column(Modifier.padding(padding)) {
            OfflineLine()
            WordsScreen(
                state,
                WordsActions(
                    onBack = onBack,
                    onSearch = viewModel::search,
                    onFilter = viewModel::filter,
                    onMore = { viewModel.load(more = true) },
                    onRetry = { viewModel.load() },
                    onKnown = viewModel::setKnown,
                    onDelete = viewModel::delete,
                    onOpen = { word ->
                        val itemId = word.itemId
                        val locator = word.locator
                        if (itemId != null && locator != null) {
                            scope.launch {
                                val kind = kindOf(account, itemId)
                                if (kind == null || kind.toBookFormat() == null) {
                                    Toast.makeText(context, unknown, Toast.LENGTH_LONG).show()
                                } else {
                                    onOpen(itemId, kind, word.workTitle.orEmpty(), locator.toString())
                                }
                            }
                        }
                    },
                    onExport = { format ->
                        mime = if (format == "anki") "text/plain" else "text/csv"
                        viewModel.export(format)
                    },
                ),
            )
        }
    }
    ExportDialog(exporting, viewModel::dismissExport, mime)
}

/** The kind of an item: as this phone knows it, else as the server says; null when neither does. */
private suspend fun kindOf(
    account: AccountServices,
    itemId: Long,
): ItemKind? {
    val here = account.db
        .library()
        .item(account.session.serverId, itemId)
        ?.kind
    if (here != null) return ItemKind.entries.firstOrNull { it.wire == here }
    return try {
        account.api.item(itemId).kind
    } catch (_: IOException) {
        null
    } catch (_: ApiException) {
        null
    }
}

/** The place in a locator the route carries; null when it is none. */
private fun placeOf(locator: String): BookPosition? =
    runCatching { BookPosition.fromJson(ApiJson.parseToJsonElement(locator).jsonObject) }.getOrNull()

@Composable
private fun rememberClippingPictures(
    deps: SignedInDeps,
    account: AccountServices,
): ClippingPictures {
    val context = LocalContext.current.applicationContext
    return remember(account) {
        ClippingPictures(PageImages(context, account.api, deps.pageImageLoader, deps.books, account.local), deps.pictureCache)
    }
}

private fun journalActions(
    viewModel: JournalViewModel,
    state: JournalState,
    onOpenClipping: (Clipping, title: String) -> Unit,
) = JournalActions(
    onFilter = viewModel::setFilter,
    onClippingKind = viewModel::setClippingKind,
    onClippingOrder = viewModel::setClippingOrder,
    onToggle = viewModel::toggle,
    onExpand = viewModel::expand,
    onToggleStats = viewModel::toggleStats,
    onEdit = viewModel::edit,
    onCancelEdit = viewModel::cancelEdit,
    onSave = viewModel::save,
    onDeleteReview = viewModel::deleteReview,
    onDates = viewModel::saveDates,
    onGoal = viewModel::setGoal,
    onNote = viewModel::setNote,
    onDelete = viewModel::delete,
    onEditNote = viewModel::editNote,
    onTypeNote = viewModel::typeNote,
    onCloseNote = viewModel::closeNote,
    onDiscardNote = viewModel::discardNote,
    onDraft = viewModel::draft,
    onOpenClipping = { clipping ->
        onOpenClipping(
            clipping,
            state.data
                ?.book(clipping.workId)
                ?.title
                .orEmpty(),
        )
    },
    onExport = viewModel::export,
)

@Composable
private fun BookClippingsRoute(
    deps: SignedInDeps,
    account: AccountServices,
    viewModel: JournalViewModel,
    series: SeriesRepository,
    workId: Long?,
    clippingId: String?,
    onBack: () -> Unit,
    onOpenClipping: (Clipping, title: String) -> Unit,
    onOpenBook: (workId: Long) -> Unit,
) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    val pictures = rememberClippingPictures(deps, account)
    LaunchedEffect(viewModel) { viewModel.refresh() }
    val book = workId ?: state.data
        ?.clippings
        ?.firstOrNull { it.id == clippingId }
        ?.workId
    val volumes = rememberVolumeOrder(series, book?.let { state.data?.book(it)?.seriesId })
    Scaffold(containerColor = MaterialTheme.colorScheme.background) { padding ->
        Column(Modifier.padding(padding)) {
            OfflineLine()
            BookClippingsScreen(
                state = state,
                actions = journalActions(viewModel, state, onOpenClipping).copy(onOpenBook = onOpenBook),
                workId = workId,
                clippingId = clippingId,
                volumes = volumes,
                loadImage = pictures::load,
                onBack = onBack,
            )
        }
    }
}

/** The series' volumes in reading order: as stored from earlier, then as the server says now; empty when not known. */
@Composable
private fun rememberVolumeOrder(
    series: SeriesRepository,
    seriesId: Long?,
): List<Long> {
    val volumes by
        produceState(emptyList<Long>(), series, seriesId) {
            val id = seriesId ?: return@produceState
            series.cachedDetail(id)?.let { detail -> value = detail.volumes.map { it.workId } }
            try {
                value = series.detail(id).volumes.map { it.workId }
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                // offline: what was stored, or the books' own series index
            }
        }
    return volumes
}

/** The clippings of a comic: what its reader offers, the crop frame, and the region it was opened at. */
@Composable
private fun ComicClipping(
    deps: SignedInDeps,
    itemId: Long,
    openedAt: String?,
    onShowList: (workId: Long?) -> Unit,
    returnPage: Int?,
    onReturn: () -> Unit,
    reader: @Composable (ComicClips?) -> Unit,
) {
    val account = deps.account
    if (account == null) {
        reader(null)
        return
    }
    val mine by remember(account, itemId) { account.clippings.observeItem(itemId) }.collectAsStateWithLifecycle(emptyList())
    var cropping by rememberSaveable { mutableStateOf<Int?>(null) }
    val context = LocalContext.current.applicationContext
    val images =
        remember(account) { PageImages(context, account.api, deps.pageImageLoader, deps.books, account.local) }
    val ask = rememberSaveSheet(account.clippings, deps.saveScope)
    val spot = mine.firstOrNull { it.id == openedAt }
    reader(
        ComicClips(
            count = mine.size,
            onSavePage = { page -> ask(PendingClip.Page(itemId, page)) },
            onSaveRegion = { cropping = it },
            onShowList = { onShowList(mine.firstOrNull()?.workId) },
            returnPage = returnPage,
            onReturn = onReturn,
            outline =
                spot?.rect?.takeIf { spot.pageIndex != null }?.let {
                    PageOutline(spot.pageIndex!!, it.x.toFloat(), it.y.toFloat(), it.w.toFloat(), it.h.toFloat())
                },
        ),
    )
    cropping?.let { page ->
        CropOverlay(
            load = { images.page(itemId, ItemKind.Comic, page, CROP_WIDTH) },
            onDismiss = { cropping = null },
            onSave = { rect, note -> clipPage(account.clippings, itemId, page, rect, note) },
        )
    }
}

private const val CROP_WIDTH = 1600

/** What the crop frame saves: the whole page is a page, not a region. True when it is stored. */
private suspend fun clipPage(
    clippings: ClippingRepository,
    itemId: Long,
    page: Int,
    rect: PageRect,
    note: String,
): Boolean {
    val result =
        if (rect == PageRect.WHOLE) {
            clippings.savePage(itemId, page, note)
        } else {
            clippings.saveRegion(itemId, page, rect, note)
        }
    return result is ClipResult.Saved
}

/** The ebook reader with its highlights, the popup over a selection, reading aloud and the export. */
@Composable
private fun BookReaderRoute(
    session: ActiveSession,
    deps: SignedInDeps,
    viewModel: ReaderViewModel,
    itemId: Long,
    kind: ItemKind,
    /** The clipping the book was opened at. */
    openedAt: String?,
    onExit: () -> Unit,
    onShowClippings: (workId: Long?) -> Unit,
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
                factory =
                    viewModelFactory {
                        initializer { LookupViewModel(languages, deps.api, deps.onUnauthorized, account?.settings) }
                    },
            )
        }
    val mine by
        remember(account, itemId) { account?.clippings?.observeItem(itemId) ?: flowOf(emptyList()) }
            .collectAsStateWithLifecycle(emptyList())
    var cropping by rememberSaveable { mutableStateOf<Int?>(null) }
    var shownRegion by rememberSaveable { mutableStateOf(false) }
    val ask = account?.let { rememberSaveSheet(it.clippings, deps.saveScope) }
    val context = LocalContext.current.applicationContext
    val refusals =
        mapOf(
            ClipRefusal.TextTooLong to refusalText(ClipRefusal.TextTooLong),
            ClipRefusal.TooMany to refusalText(ClipRefusal.TooMany),
            ClipRefusal.UnknownBook to refusalText(ClipRefusal.UnknownBook),
        )
    val latestMine by rememberUpdatedState(mine)
    val clips =
        remember(account, itemId) {
            account?.let { a ->
                ReaderClips(
                    count = a.clippings.observeItem(itemId).map { it.size },
                    quote = { locator, highlightId ->
                        val refusal = a.clippings.quoteRefusal(locator)
                        if (refusal == null) ask?.invoke(PendingClip.Quote(itemId, locator, highlightId))
                        refusal?.let { refusals[it] }
                    },
                    showList = { onShowClippings(latestMine.firstOrNull()?.workId) },
                    savePage =
                        if (kind == ItemKind.Pdf) ({ page -> ask?.invoke(PendingClip.Page(itemId, page)) }) else null,
                    saveRegion = if (kind == ItemKind.Pdf) ({ page -> cropping = page }) else null,
                )
            }
        }
    val spot = mine.firstOrNull { it.id == openedAt }
    val ownFonts = rememberOwnFonts(account, deps.saveScope)
    // What other devices marked since the last pull. The book comes first: it is on the same line.
    LaunchedEffect(itemId) {
        viewModel.load.first { it is ReaderLoad.Ready }
        delay(MARKS_AFTER_MS)
        deps.syncNow()
    }
    ReaderScreen(
        viewModel,
        onExit = onExit,
        notes = notes,
        lookup =
            lookup?.let { model ->
                SelectionLookup(
                    canTranslate = { model.canTranslate(it) },
                    canLookUp = ::canLookUp,
                    looked = { selection, language ->
                        account?.let { a ->
                            deps.saveScope.launch { a.words.looked(selection, language, itemId) }
                        }
                    },
                ) { translate, text, language ->
                    val kind = if (translate) LookupKind.Translation else LookupKind.Dictionary
                    LookupPanel(model, kind, text, language)
                }
            },
        readAloud = deps.readAloud,
        clips = clips,
        spot = spot?.locator,
        ownFonts = ownFonts,
        onProblem = { deps.crashes?.caught(it) },
    )
    ExportDialog(exporting, export::dismiss)
    if (account != null) {
        val images =
            remember(account) { PageImages(context, account.api, deps.pageImageLoader, deps.books, account.local) }
        cropping?.let { page ->
            CropOverlay(
                load = { images.page(itemId, ItemKind.Pdf, page, CROP_WIDTH) },
                onDismiss = { cropping = null },
                onSave = { rect, note -> clipPage(account.clippings, itemId, page, rect, note) },
            )
        }
        // A PDF's pages are drawn by Readium, which takes no outline: the region is shown over the page.
        val region = spot?.takeIf { kind == ItemKind.Pdf }?.rect
        val regionPage = spot?.pageIndex
        if (region != null && regionPage != null && !shownRegion) {
            CropOverlay(
                load = { images.page(itemId, ItemKind.Pdf, regionPage, CROP_WIDTH) },
                onDismiss = { shownRegion = true },
                onSave = null,
                initial = region,
            )
        }
    }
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

/** The bar of the loaded book. It reads the player's state itself, so that only this follows its position. */
@Composable
private fun MiniPlayerRoute(
    playback: PlaybackPort,
    onOpen: () -> Unit,
    modifier: Modifier,
) {
    val player by playback.state.collectAsStateWithLifecycle()
    MiniPlayer(
        state = player,
        onToggle = playback::toggle,
        onOpen = onOpen,
        onClose = playback::close,
        onRetry = { player.itemId?.let { playback.open(it, play = true) } },
        modifier = modifier,
    )
}

/** The full player with the bookmarks of the book that is loaded. */
@Composable
private fun PlayerRoute(
    session: ActiveSession,
    deps: SignedInDeps,
    onClose: () -> Unit,
    onShowClippings: (workId: Long?) -> Unit,
) {
    val player by deps.playback.state.collectAsStateWithLifecycle()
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
    val mine by
        remember(account, itemId) {
            if (account != null && itemId != null) account.clippings.observeItem(itemId) else flowOf(emptyList())
        }.collectAsStateWithLifecycle(emptyList())
    val ask = account?.let { rememberSaveSheet(it.clippings, deps.saveScope) }
    val moments =
        if (account == null || itemId == null) {
            null
        } else {
            MomentActions(
                // What was just heard: the seconds that end now.
                onSave = { span ->
                    val now = deps.playback.state.value.positionS
                    ask?.invoke(PendingClip.Moment(itemId, (now - span).coerceAtLeast(0.0), minOf(span.toDouble(), now)))
                },
                count = mine.size,
                onShowList = { onShowClippings(player.workId) },
            )
        }
    PlayerScreen(state = player, actions = playerActions(deps.playback, onClose), bookmarks = bookmarks, moments = moments)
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
                        LibrariesViewModel(account.libraries, deps.onUnauthorized)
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
                            deps.account?.settings,
                            deps.account?.words?.available ?: flowOf(false),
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
            onAppLanguage = viewModel::setAppLanguage,
            onKeepWords = viewModel::setKeepWords,
        ),
    )
}

@Composable
private fun RowScope.TabItem(
    @StringRes label: Int,
    icon: ImageVector,
    selected: Boolean,
    dot: Boolean = false,
    onClick: () -> Unit,
) {
    val attention = stringResource(R.string.menu_attention)
    NavigationBarItem(
        selected = selected,
        onClick = onClick,
        icon = {
            BadgedBox(badge = { if (dot) Badge(Modifier.testTag(MenuTags.DOT)) }) {
                Icon(icon, contentDescription = null)
            }
        },
        label = { Text(stringResource(label)) },
        // On the tab itself: a labelled item drops what its icon says, so TalkBack would not mention the dot.
        modifier = Modifier.testTag("tab-$label").semantics { if (dot) stateDescription = attention },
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
    onReturn = playback::returnToPlace,
    onContinueFromHere = playback::continueFromHere,
    onSkipSilence = playback::setSkipSilence,
    onLouder = playback::setLouder,
    onRewindAfterPause = playback::setRewindAfterPause,
    onChapterButtons = playback::setChapterButtons,
    onUndoJump = playback::undoJump,
    onAcceptInStep = playback::acceptInStep,
    onDismissInStep = playback::dismissInStep,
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
    onLook: (WorkItem, title: String) -> Unit,
    onOpenSeries: (Long) -> Unit,
    onOpenFolder: (Long) -> Unit,
    onIdentify: (Long) -> Unit,
    onJournal: (workId: Long, edit: Boolean) -> Unit,
    onClippings: (workId: Long) -> Unit,
    onGenre: (slug: String) -> Unit,
    onOpenSimilar: (Long) -> Unit,
    onNotice: (String) -> Unit,
) {
    // A book from the phone (ADR 0024) has a page of its own.
    if (PhoneIds.isPhone(workId) && account != null) {
        PhoneBookRoute(account, session, workId, onBack, onRead, onListen) { onClippings(workId) }
        return
    }
    val viewModel: WorkDetailViewModel =
        viewModel(
            key = "work-${session.serverId}-${session.signedInAt}-$workId",
            factory = viewModelFactory { initializer { WorkDetailViewModel(library.repository, workId, account) } },
        )
    val state by viewModel.state.collectAsStateWithLifecycle()
    // Again each time the page is shown: a book was read or listened to meanwhile.
    LaunchedEffect(viewModel, state.work?.items) { viewModel.checkInStep() }
    val export = exportViewModel(session, account, null)
    val exporting by export.state.collectAsStateWithLifecycle()
    // "Follow the voice…" (ADR 0040): for an admin, on a book with both an EPUB and an audiobook.
    val follow: FollowVoiceViewModel? =
        account
            ?.takeIf { session.user.role == Role.Admin }
            ?.let { it ->
                viewModel(
                    key = "follow-${session.serverId}-${session.signedInAt}-$workId",
                    factory = viewModelFactory { initializer { FollowVoiceViewModel(it.api, workId) } },
                )
            }
    val followState = follow?.state?.collectAsStateWithLifecycle()?.value
    val both =
        state.work?.items.orEmpty().let { items ->
            items.any { it.kind == ItemKind.Epub } && items.any { it.kind == ItemKind.Audio }
        }
    LaunchedEffect(follow, both) { if (both) follow?.refresh() }
    if (follow != null && followState?.open == true) {
        FollowVoiceDialog(
            followState,
            FollowVoiceActions(
                onInstall = follow::install,
                onCancelInstall = follow::cancelInstall,
                onStart = follow::start,
                onAccept = follow::accept,
                onRemove = follow::remove,
                onRefresh = follow::refresh,
                onClose = follow::close,
            ),
        )
    }
    val uriHandler = LocalUriHandler.current
    val context = LocalContext.current
    val noBrowser = stringResource(R.string.detail_no_browser)
    val resources = LocalResources.current
    val deleted = state.deleted
    LaunchedEffect(deleted) {
        if (deleted == null) return@LaunchedEffect
        viewModel.deletedShown()
        library.listChanged()
        account?.similarShown?.clear()
        if (deleted.wholeBook) {
            onNotice(resources.getString(R.string.delete_moved, deleted.title))
            // Beside the list there is no page to leave: the pane empties.
            if (onBack != null) onBack() else library.select(null)
        }
    }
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
        onFollowVoice = follow?.takeIf { followState?.possible == true }?.let { it::open },
        onJournal = if (account == null) null else ({ edit -> onJournal(workId, edit) }),
        onClippings = { onClippings(workId) },
        onGenre = onGenre,
        similar = rememberSimilar(account, workId),
        onOpenSimilar = onOpenSimilar,
        onRetry = viewModel::retry,
        onBack = onBack,
        onAskInStep = viewModel::askInStep,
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
        onLook = { item ->
            onLook(
                item,
                state.work
                    ?.summary
                    ?.title
                    .orEmpty(),
            )
        },
        onOpenSeries = onOpenSeries,
        onSaveAbout = viewModel::saveAbout,
        deleteActions =
            DeleteActions(
                onAsk = viewModel::askDelete,
                onChoose = viewModel::chooseDelete,
                onConfirm = viewModel::confirmDelete,
                onDismiss = viewModel::dismissDelete,
            ),
    )
    ExportDialog(exporting, export::dismiss)
}

@Composable
private fun TrashRoute(
    session: ActiveSession,
    library: LibraryViewModel,
    onBack: () -> Unit,
) {
    val viewModel: TrashViewModel =
        viewModel(
            key = "trash-${session.serverId}-${session.user.id}-${session.signedInAt}",
            factory = viewModelFactory { initializer { TrashViewModel(library.repository, library::listChanged) } },
        )
    // Each visit shows the trash as it is now.
    LaunchedEffect(viewModel) { viewModel.refresh() }
    val state by viewModel.state.collectAsStateWithLifecycle()
    TrashScreen(
        state,
        onBack = onBack,
        onRefresh = viewModel::retry,
        onRestore = viewModel::restore,
        onDeleteForever = viewModel::deleteForever,
        onEmpty = viewModel::emptyTrash,
        onNoticeShown = viewModel::noticeShown,
    )
}

@Composable
private fun IdentifyRoute(
    repository: LibraryRepository,
    workId: Long,
    /** It worked; true: for all volumes of a series. */
    onIdentified: (series: Boolean) -> Unit,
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
    LaunchedEffect(done) {
        if (done) {
            onIdentified(state.inSeries)
            onBack()
        }
    }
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
    viewModel: LibraryViewModel,
    onAddBooks: (() -> Unit)?,
    selectionViewModel: SelectionViewModel?,
    notificationPrompt: NotificationPrompt,
    twoPane: Boolean,
    onOpenWork: (Long) -> Unit,
    onContinue: (ContinueItem) -> Unit,
    onContinueOther: (ContinueItem, ContinueOther) -> Unit,
    /** A tap on a series card (ADR 0034). */
    onOpenSeries: (Long) -> Unit,
    seriesView: @Composable (Modifier, CardSelection?) -> Unit,
    foldersView: (@Composable (Modifier) -> Unit)?,
    detailPane: @Composable (Long?) -> Unit,
) {
    val works = viewModel.works.collectAsLazyPagingItems()
    val continueItems by viewModel.continueItems.collectAsStateWithLifecycle()
    val view by viewModel.view.collectAsStateWithLifecycle()
    // Null: not known yet, shown as the newer list (an older server adds its Series view when it says so).
    val entries = viewModel.entries.collectAsStateWithLifecycle().value != false
    val filter by viewModel.filter.collectAsStateWithLifecycle()
    val offline by viewModel.offline.collectAsStateWithLifecycle()
    val selected by viewModel.selectedWork.collectAsStateWithLifecycle()
    val hiddenIds by viewModel.hiddenIds.collectAsStateWithLifecycle()
    val query by viewModel.query.collectAsStateWithLifecycle()
    val filterChanged by viewModel.changed.collectAsStateWithLifecycle()
    val options by viewModel.options.collectAsStateWithLifecycle()
    var choosingFilters by rememberSaveable { mutableStateOf(false) }
    val shelved by viewModel.shelved.collectAsStateWithLifecycle()
    val myOrderShelf by viewModel.myOrderShelf.collectAsStateWithLifecycle()
    val shelfOrder by viewModel.shelfOrder.collectAsStateWithLifecycle()
    val foundTags by viewModel.foundTags.collectAsStateWithLifecycle()
    val goneFilter by viewModel.goneFilter.collectAsStateWithLifecycle()
    val shelfProblem by viewModel.shelfProblem.collectAsStateWithLifecycle()
    val sort by viewModel.sort.collectAsStateWithLifecycle()
    val seriesSort by viewModel.seriesSort.collectAsStateWithLifecycle()
    val onPhone = filter.onPhone
    val onThisPhone by viewModel.onThisPhoneCards.collectAsStateWithLifecycle()
    val phoneBooks by viewModel.phoneBooks.collectAsStateWithLifecycle()
    val selection = selectionViewModel?.selection?.collectAsStateWithLifecycle()?.value ?: Selection()
    val seriesBooks = selectionViewModel
        ?.seriesBooks
        ?.collectAsStateWithLifecycle()
        ?.value
        .orEmpty()
    val cards =
        selectionViewModel?.let { model ->
            remember(selection.active, selection.ids, seriesBooks, model) {
                CardSelection(
                    selection.active,
                    selection.ids,
                    seriesBooks,
                    model::toggleSeries,
                    model::needSeries,
                    model::toggle,
                )
            }
        }
    if (selectionViewModel != null) {
        val onShelves by viewModel.shelf.collectAsStateWithLifecycle()
        val search = SelectionSearch(view, query, filter, sort, seriesSort, entries, onShelves)
        LaunchedEffect(search) { selectionViewModel.onSearch(search) }
    }
    Scaffold(
        containerColor = MaterialTheme.colorScheme.background,
    ) { padding ->
        val library: @Composable (Modifier) -> Unit = { modifier ->
            Column(modifier.fillMaxSize()) {
                LibraryTop(
                    view = view,
                    onViewChange = viewModel::onViewChange,
                    query = query,
                    onQueryChange = viewModel::onQueryChange,
                    filterCount = if (shelved) filter.shelvedCount else filter.count,
                    views =
                        when {
                            shelved -> emptyList()
                            entries -> listOf(LibraryView.Books, LibraryView.Folders)
                            else -> LibraryView.entries
                        },
                    sortButton = {
                        when (view) {
                            LibraryView.Books -> {
                                SortButton(
                                    sort,
                                    options.newServer,
                                    viewModel::chooseSort,
                                    viewModel::useSortAsDefault,
                                    myOrder = myOrderShelf != null,
                                )
                            }

                            LibraryView.Series -> {
                                if (options.newServer) SeriesSortButton(seriesSort, viewModel::chooseSeriesSort)
                            }

                            LibraryView.Folders -> {}
                        }
                    },
                    onFilter = {
                        viewModel.refreshOptions()
                        choosingFilters = true
                    },
                    actions = {
                        // No title bar: they sit at the end of the search row, so the list gets that height.
                        if (selectionViewModel != null && view != LibraryView.Folders) {
                            val shelf = filter.shelves.singleOrNull()?.takeIf { shelved }
                            LibrarySelectionMenu(selectionViewModel, selection, onAddBooks, shelf, notificationPrompt)
                        }
                    },
                )
                if (selectionViewModel != null) SelectionLine(selection, selectionViewModel::clear)
                val unchecked by viewModel.unchecked.collectAsStateWithLifecycle()
                ActiveFilterLine(
                    filter,
                    filterChanged,
                    options,
                    viewModel::clearFilter,
                    viewModel::backToDefault,
                    unchecked = unchecked,
                )
                if (offline && !onPhone) {
                    OfflineBanner(onShowOnPhone = if (viewModel.hasLocal) viewModel::showOnPhone else null)
                }
                // A search that finds nothing within a filter offers to look everywhere.
                val everywhere: (() -> Unit)? =
                    if (query.isNotBlank() && filter.narrows) {
                        { viewModel.applyFilter(LibraryFilter(showHidden = filter.showHidden)) }
                    } else {
                        null
                    }
                // With shelves the Sort button is on a line of the list itself, and the top has no row for it.
                val heading: (@Composable () -> Unit)? =
                    if (shelved) {
                        {
                            LibraryHeading(filtering = query.isNotBlank() || filter.narrows) {
                                SortButton(
                                    sort,
                                    options.newServer,
                                    viewModel::chooseSort,
                                    viewModel::useSortAsDefault,
                                    myOrder = myOrderShelf != null,
                                    words = true,
                                )
                            }
                        }
                    } else {
                        null
                    }
                Box(Modifier.weight(1f).fillMaxWidth()) {
                    when (view) {
                        LibraryView.Books -> {
                            val order = shelfOrder
                            if (order != null) {
                                ShelfOrderList(
                                    order,
                                    onOpenWork,
                                    viewModel::moveInShelf,
                                    onRemove = { viewModel.removeFromShelf(order.shelf, it) },
                                    selection = cards,
                                    heading = heading,
                                )
                                return@Box
                            }
                            if (onPhone) {
                                LocalBooksContent(
                                    books = onThisPhone,
                                    filtering = query.isNotBlank() || filter.narrows,
                                    selectedWorkId = if (twoPane) selected else null,
                                    onOpenWork = onOpenWork,
                                    minCellWidth = if (twoPane) 120 else 128,
                                    hiddenIds = hiddenIds,
                                    onSearchWithoutFilters = everywhere,
                                    selection = cards,
                                    onOpenSeries = onOpenSeries,
                                    series = SeriesWords(filter, query.isNotBlank()),
                                    heading = heading,
                                )
                                return@Box
                            }
                            LibraryContent(
                                works = works,
                                continueItems = continueItems,
                                filtering = query.isNotBlank() || filter.narrows,
                                selectedWorkId = if (twoPane) selected else null,
                                onRefresh = {
                                    viewModel.sync()
                                    works.refresh()
                                    viewModel.refreshContinue()
                                },
                                onOpenWork = onOpenWork,
                                onContinue = onContinue,
                                onContinueOther = onContinueOther,
                                onRetry = viewModel::retryNow,
                                minCellWidth = if (twoPane) 120 else 128,
                                hiddenIds = hiddenIds,
                                phoneBooks = phoneBooks,
                                sort = sort,
                                onSearchWithoutFilters = everywhere,
                                selection = cards,
                                entries = entries,
                                onOpenSeries = onOpenSeries,
                                series = SeriesWords(filter, query.isNotBlank()),
                                heading = heading,
                            )
                        }

                        LibraryView.Series -> {
                            seriesView(Modifier.fillMaxSize(), cards)
                        }

                        LibraryView.Folders -> {
                            foldersView?.invoke(Modifier.fillMaxSize())
                        }
                    }
                }
            }
        }
        if (choosingFilters) {
            FilterSheet(
                filter,
                options,
                hasPhone = viewModel.hasLocal,
                canHide = viewModel.hasHidden,
                onApply = {
                    viewModel.applyFilter(it)
                    choosingFilters = false
                },
                onMakeDefault = {
                    viewModel.makeDefault(it)
                    choosingFilters = false
                },
                onDismiss = { choosingFilters = false },
                shelves =
                    ShelfSheetActions(
                        onApplySaved = {
                            viewModel.applySaved(it)
                            choosingFilters = false
                        },
                        onSave = viewModel::saveFilter,
                        onRenameSaved = viewModel::renameSaved,
                        onDeleteSaved = viewModel::deleteSaved,
                        onRenameShelf = viewModel::renameShelf,
                        onShelfOrdered = viewModel::setShelfOrdered,
                        onDeleteShelf = viewModel::deleteShelf,
                        onTagQuery = viewModel::onTagQuery,
                    ),
                foundTags = foundTags,
                offline = offline,
            )
        }
        goneFilter?.let { name ->
            AlertDialog(
                onDismissRequest = viewModel::goneFilterShown,
                text = { Text(stringResource(R.string.saved_filter_shelf_gone, name)) },
                confirmButton = { TextButton(onClick = viewModel::goneFilterShown) { Text(stringResource(R.string.ok)) } },
            )
        }
        shelfProblem?.let { problem ->
            AlertDialog(
                onDismissRequest = viewModel::shelfProblemShown,
                text = { Text(shelfProblemText(problem)) },
                confirmButton = { TextButton(onClick = viewModel::shelfProblemShown) { Text(stringResource(R.string.ok)) } },
            )
        }
        if (selectionViewModel != null) {
            val dialog by selectionViewModel.dialog.collectAsStateWithLifecycle()
            SelectionDialogs(
                dialog,
                onConfirmHide = selectionViewModel::confirmHide,
                onFolder = selectionViewModel::addToFolder,
                onShelf = selectionViewModel::addToFolder,
                onNewShelf = selectionViewModel::addToNewShelf,
                onDismiss = selectionViewModel::dismissDialog,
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
        if (selectionViewModel != null) {
            val message by selectionViewModel.message.collectAsStateWithLifecycle()
            Box(Modifier.padding(padding).fillMaxSize(), contentAlignment = Alignment.BottomCenter) {
                SelectionSnackbar(message, selectionViewModel::undo, selectionViewModel::messageShown)
            }
        }
    }
    // Composed only while selecting, so that it comes before any other Back handling.
    if (selection.active) BackHandler { selectionViewModel?.clear() }
}

/** The ⋮ of the search row, wired to the selection. */
@Composable
private fun LibrarySelectionMenu(
    model: SelectionViewModel,
    selection: Selection,
    onAddBooks: (() -> Unit)?,
    /** The one shelf the Library is filtered by. */
    shelf: Long? = null,
    notificationPrompt: NotificationPrompt,
) {
    val count by model.matchCount.collectAsStateWithLifecycle()
    val canUnhide by model.canUnhide.collectAsStateWithLifecycle()
    val busy by model.busy.collectAsStateWithLifecycle()
    SelectionMenu(
        selection = selection,
        matchCount = count,
        canUnhide = canUnhide,
        busy = busy,
        onOpen = model::countMatching,
        onSelect = model::start,
        onSelectAll = model::selectAll,
        onAddToFolder = model::chooseFolder,
        onHide = model::hide,
        onUnhide = model::unhide,
        onClear = model::clear,
        onAddBooks = onAddBooks,
        onRemoveFromShelf = shelf?.let { { model.removeFromShelf(it) } },
        onDownloadAll =
            shelf?.takeIf { model.downloads != null }?.let {
                { notificationPrompt.start { model.downloadShelf(it) } }
            },
    )
    model.downloads?.let { requester ->
        val prompt by requester.prompt.collectAsStateWithLifecycle()
        DownloadPromptDialog(prompt, onConfirm = requester::confirm, onDismiss = requester::dismiss)
    }
}

/** The Series view: the server's series, searched by name, the filter counted volume by volume. */
@Composable
private fun SeriesLibraryView(
    library: LibraryViewModel,
    series: SeriesListViewModel,
    onOpen: (Long) -> Unit,
    modifier: Modifier = Modifier,
    selection: CardSelection? = null,
    selecting: SelectionViewModel? = null,
) {
    val state by series.state.collectAsStateWithLifecycle()
    // Hidden here and perhaps not by the server yet.
    val hiddenHere = selecting
        ?.hiddenSeries
        ?.collectAsStateWithLifecycle()
        ?.value
        .orEmpty()
    val filter by library.filter.collectAsStateWithLifecycle()
    val query by library.query.collectAsStateWithLifecycle()
    val matching by library.matching.collectAsStateWithLifecycle()
    val seriesSort by library.seriesSort.collectAsStateWithLifecycle()
    LaunchedEffect(seriesSort) { series.setSort(seriesSort) }
    LaunchedEffect(query) { series.onQueryChange(query) }
    LaunchedEffect(filter.showHidden) { series.setIncludeHidden(filter.showHidden) }
    // After the order and the filter are set, so that it is asked for once.
    LaunchedEffect(series) { series.shown() }
    SeriesListScreen(
        state =
            if (filter.showHidden || hiddenHere.isEmpty()) {
                state
            } else {
                state.copy(items = state.items.filterNot { it.id in hiddenHere })
            },
        onQueryChange = library::onQueryChange,
        onOpen = onOpen,
        onLoadMore = series::loadMore,
        onRetry = series::retry,
        modifier = modifier,
        showSearch = false,
        // Until the answer is in, nothing is left out.
        matching = if (filter.narrows) matching?.perSeries else null,
        matchLabel = matchLabel(filter),
        selection = selection,
    )
}

/** "3 of 7 as audiobook" for one format; "3 of 7 in the filter" for anything else. */
@Composable
private fun matchLabel(filter: LibraryFilter): String {
    val format = filter.formats.singleOrNull()?.takeIf { filter.count == 1 }
    return when (format) {
        null -> stringResource(R.string.series_matching_filter)
        ItemKind.Audio -> stringResource(R.string.filter_audio)
        ItemKind.Comic -> stringResource(R.string.filter_comic)
        else -> format.label()
    }
}

/** The Folders view: every folder, with the count of what the filter leaves in it. */
@Composable
private fun FoldersLibraryView(
    library: LibraryViewModel,
    folders: FoldersViewModel,
    onOpen: (Long) -> Unit,
    modifier: Modifier = Modifier,
) {
    val state by folders.state.collectAsStateWithLifecycle()
    val members by folders.members.collectAsStateWithLifecycle()
    val filter by library.filter.collectAsStateWithLifecycle()
    val query by library.query.collectAsStateWithLifecycle()
    val matching by library.matching.collectAsStateWithLifecycle()
    val smart = state.rows.filter { it.folder.smart }.map { it.folder.id }
    LaunchedEffect(filter.narrows, smart) { if (filter.narrows) folders.refreshSmart(smart) }
    val found = matching?.takeIf { filter.narrows }
    FoldersScreen(
        state = state,
        actions =
            FoldersActions(
                onOpen = onOpen,
                onCreate = folders::create,
                onRename = folders::rename,
                onMove = folders::move,
                onDelete = folders::delete,
                onDismissMessage = folders::dismissMessage,
            ),
        modifier = modifier,
        showTitle = false,
        query = query,
        counts = found?.let { match -> members.mapValues { (_, ids) -> ids.count { it in match.ids } } },
    )
}
