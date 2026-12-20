package app.moreader.ui

import android.os.Build
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Person
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.VerticalDivider
import androidx.compose.material3.adaptive.currentWindowAdaptiveInfoV2
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import androidx.navigation.NavType
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.rememberNavController
import androidx.navigation.navArgument
import androidx.paging.compose.collectAsLazyPagingItems
import androidx.window.core.layout.WindowSizeClass
import app.moreader.AppContainer
import app.moreader.R
import app.moreader.data.repo.ActiveSession
import app.moreader.data.repo.LibraryRepository
import app.moreader.data.repo.SessionManager
import app.moreader.data.repo.SessionState
import app.moreader.ui.common.LogoImage
import app.moreader.ui.common.MessageState
import app.moreader.ui.detail.WorkDetailScreen
import app.moreader.ui.detail.WorkDetailViewModel
import app.moreader.ui.library.LibraryContent
import app.moreader.ui.library.LibraryViewModel
import app.moreader.ui.onboarding.OnboardingActions
import app.moreader.ui.onboarding.OnboardingScreen
import app.moreader.ui.onboarding.OnboardingViewModel
import kotlinx.coroutines.launch

/** Loading, onboarding or the signed-in app, depending on the stored session. */
@Composable
fun AppRoot(container: AppContainer) {
    val state by container.sessions.state.collectAsStateWithLifecycle()
    Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
        when (val current = state) {
            SessionState.Loading -> {
                Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    LogoImage(Modifier.height(120.dp))
                }
            }

            is SessionState.SignedOut -> {
                OnboardingRoute(container.sessions, current)
            }

            is SessionState.SignedIn -> {
                SignedInRoot(
                    session = current.session,
                    createRepository = { container.libraryRepository(current.session) },
                    onSignOut = { container.sessions.signOut() },
                )
            }
        }
    }
}

@Composable
fun OnboardingRoute(
    sessions: SessionManager,
    state: SessionState.SignedOut,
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

private const val ROUTE_LIBRARY = "library"
private const val ROUTE_WORK = "work/{id}"

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SignedInRoot(
    session: ActiveSession,
    createRepository: () -> LibraryRepository,
    onSignOut: suspend () -> Unit,
) {
    val libraryViewModel: LibraryViewModel =
        viewModel(
            // One per sign-in: a cached list from before a sign-out must not come back with the next login.
            key = "library-${session.serverId}-${session.user.id}-${session.signedInAt}",
            factory = viewModelFactory { initializer { LibraryViewModel(createRepository()) } },
        )
    val windowSize = currentWindowAdaptiveInfoV2().windowSizeClass
    // List and detail side by side from 840 dp wide (large tablets, unfolded foldables).
    val twoPane = windowSize.isWidthAtLeastBreakpoint(WindowSizeClass.WIDTH_DP_EXPANDED_LOWER_BOUND)
    val navController = rememberNavController()
    val scope = rememberCoroutineScope()

    fun openWork(id: Long) {
        libraryViewModel.select(id)
        if (!twoPane) navController.navigate("work/$id") { launchSingleTop = true }
    }

    NavHost(navController, startDestination = ROUTE_LIBRARY) {
        composable(ROUTE_LIBRARY) {
            LibraryScaffold(
                session = session,
                viewModel = libraryViewModel,
                twoPane = twoPane,
                onOpenWork = ::openWork,
                onSignOut = { scope.launch { onSignOut() } },
                detailPane = { id ->
                    if (id == null) {
                        MessageState(stringResource(R.string.select_book), null)
                    } else {
                        WorkDetailRoute(session, libraryViewModel, id, onBack = null)
                    }
                },
            )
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
                WorkDetailRoute(session, libraryViewModel, id, onBack = { navController.popBackStack() })
            }
        }
    }
}

@Composable
private fun WorkDetailRoute(
    session: ActiveSession,
    library: LibraryViewModel,
    workId: Long,
    onBack: (() -> Unit)?,
) {
    val viewModel: WorkDetailViewModel =
        viewModel(
            key = "work-${session.serverId}-${session.signedInAt}-$workId",
            factory = viewModelFactory { initializer { WorkDetailViewModel(library.repository, workId) } },
        )
    val state by viewModel.state.collectAsStateWithLifecycle()
    WorkDetailScreen(state, onRetry = viewModel::refresh, onBack = onBack)
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun LibraryScaffold(
    session: ActiveSession,
    viewModel: LibraryViewModel,
    twoPane: Boolean,
    onOpenWork: (Long) -> Unit,
    onSignOut: () -> Unit,
    detailPane: @Composable (Long?) -> Unit,
) {
    val works = viewModel.works.collectAsLazyPagingItems()
    val continueItems by viewModel.continueItems.collectAsStateWithLifecycle()
    val query by viewModel.query.collectAsStateWithLifecycle()
    val kind by viewModel.kind.collectAsStateWithLifecycle()
    val offline by viewModel.offline.collectAsStateWithLifecycle()
    val selected by viewModel.selectedWork.collectAsStateWithLifecycle()
    var menuOpen by remember { mutableStateOf(false) }

    Scaffold(
        containerColor = MaterialTheme.colorScheme.background,
        topBar = {
            TopAppBar(
                title = { Text(stringResource(R.string.app_name)) },
                actions = {
                    IconButton(onClick = { menuOpen = true }) {
                        Icon(Icons.Filled.Person, contentDescription = stringResource(R.string.menu_account))
                    }
                    DropdownMenu(expanded = menuOpen, onDismissRequest = { menuOpen = false }) {
                        DropdownMenuItem(
                            text = { Text(stringResource(R.string.menu_signed_in_as, session.user.username)) },
                            onClick = {},
                            enabled = false,
                        )
                        DropdownMenuItem(
                            text = { Text(stringResource(R.string.menu_server, session.serverName, session.baseUrl.host)) },
                            onClick = {},
                            enabled = false,
                        )
                        DropdownMenuItem(
                            text = { Text(stringResource(R.string.menu_sign_out)) },
                            onClick = {
                                menuOpen = false
                                onSignOut()
                            },
                        )
                    }
                },
            )
        },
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
                },
                onOpenWork = onOpenWork,
                modifier = modifier,
                minCellWidth = if (twoPane) 120 else 128,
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
