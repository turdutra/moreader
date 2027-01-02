package app.moreader

import android.content.Context
import android.content.Intent
import android.net.ConnectivityManager
import android.net.LinkProperties
import android.net.Network
import android.os.Build
import android.os.SystemClock
import android.util.Log
import androidx.room.withTransaction
import app.moreader.ahead.AheadConditions
import app.moreader.ahead.AheadLine
import app.moreader.ahead.ContinueAhead
import app.moreader.ahead.NextVolumeAhead
import app.moreader.ahead.PreparedPages
import app.moreader.audio.AccelerometerShake
import app.moreader.audio.CarCovers
import app.moreader.audio.ListeningOutbox
import app.moreader.audio.PlaybackManager
import app.moreader.audio.PlaybackService
import app.moreader.audio.PlaybackSession
import app.moreader.audio.PlayerPrefsStore
import app.moreader.audio.ReadAloudController
import app.moreader.audio.ResumeStore
import app.moreader.audio.SessionRouter
import app.moreader.audio.listeningSink
import app.moreader.comic.ComicSettingsStore
import app.moreader.crash.CrashLog
import app.moreader.data.ForgivingPreferences
import app.moreader.data.account.AccountSettingsRepository
import app.moreader.data.account.AccountSettingsStore
import app.moreader.data.api.MoreaderApi
import app.moreader.data.auth.AndroidKeystoreCipher
import app.moreader.data.auth.EncryptedTokenStore
import app.moreader.data.auth.TokenStore
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.download.DownloadLayout
import app.moreader.data.download.DownloadManager
import app.moreader.data.download.DownloadSettingsStore
import app.moreader.data.download.FileFetcher
import app.moreader.data.download.FinishedDownloads
import app.moreader.data.download.OpenBooks
import app.moreader.data.download.follow
import app.moreader.data.export.AnnotationExporter
import app.moreader.data.export.PhoneNotes
import app.moreader.data.fonts.FontRepository
import app.moreader.data.instep.InStepOffers
import app.moreader.data.instep.InStepStore
import app.moreader.data.instep.VoiceStore
import app.moreader.data.journal.ClippingRepository
import app.moreader.data.journal.JournalRepository
import app.moreader.data.lang.DictionaryFiles
import app.moreader.data.lang.LanguageDownloads
import app.moreader.data.lang.LanguagePrefs
import app.moreader.data.lang.LocalDictionaries
import app.moreader.data.lang.PendingPacks
import app.moreader.data.lang.StoredPendingPacks
import app.moreader.data.library.AccountLibraryFilters
import app.moreader.data.model.ItemKind
import app.moreader.data.model.Role
import app.moreader.data.net.AndroidNetworks
import app.moreader.data.net.AuthState
import app.moreader.data.net.BoundedDns
import app.moreader.data.net.CleartextPolicy
import app.moreader.data.net.HttpClientFactory
import app.moreader.data.net.LineUse
import app.moreader.data.net.NetworkPolicy
import app.moreader.data.net.Reachability
import app.moreader.data.net.forImages
import app.moreader.data.net.forTransfers
import app.moreader.data.net.savesDataOrPower
import app.moreader.data.outbox.GivenUp
import app.moreader.data.outbox.Outbox
import app.moreader.data.outbox.OutboxRunner
import app.moreader.data.outbox.OutboxTarget
import app.moreader.data.phone.DownloadKeeper
import app.moreader.data.phone.DownloadsAndPhoneBooks
import app.moreader.data.phone.LocalBooks
import app.moreader.data.phone.Media3AudioTags
import app.moreader.data.phone.PhoneBooks
import app.moreader.data.phone.PhoneIds
import app.moreader.data.phone.PhoneImporter
import app.moreader.data.phone.PhoneLinker
import app.moreader.data.phone.PhoneOwner
import app.moreader.data.preferencesFile
import app.moreader.data.reading.PrefsPaceStore
import app.moreader.data.reading.ReadingOutbox
import app.moreader.data.reading.ReadingTimer
import app.moreader.data.repo.ActiveSession
import app.moreader.data.repo.BookCache
import app.moreader.data.repo.BookRepository
import app.moreader.data.repo.LibraryRepository
import app.moreader.data.repo.Mappers
import app.moreader.data.repo.RecentFiles
import app.moreader.data.repo.SessionManager
import app.moreader.data.repo.SessionState
import app.moreader.data.sync.AnnotationRepository
import app.moreader.data.sync.BookmarkRepository
import app.moreader.data.sync.FolderRepository
import app.moreader.data.sync.HiddenRepository
import app.moreader.data.sync.LibraryVisibilityRepository
import app.moreader.data.sync.LostChanges
import app.moreader.data.sync.OutboxHandlers
import app.moreader.data.sync.OutboxKinds
import app.moreader.data.sync.PositionRule
import app.moreader.data.sync.ProgressStore
import app.moreader.data.sync.ShelfRepository
import app.moreader.data.sync.SyncRepository
import app.moreader.data.sync.SyncResult
import app.moreader.data.sync.SyncRuns
import app.moreader.data.sync.SyncWriter
import app.moreader.data.words.WordRepository
import app.moreader.feature.reader.prefs.DataStoreReaderPrefsStore
import app.moreader.feature.reader.prefs.ReaderPrefsStore
import app.moreader.marks.timed
import app.moreader.translate.MlKitTranslator
import app.moreader.ui.clippings.PictureCache
import app.moreader.ui.lang.LanguageServices
import app.moreader.ui.library.LibraryViewStore
import app.moreader.ui.library.PreferencesViewStore
import app.moreader.ui.theme.AppAppearance
import app.moreader.ui.theme.AppearanceStore
import app.moreader.update.AndroidPackageInfos
import app.moreader.update.ApkDownloader
import app.moreader.update.PackageInstallerApkInstaller
import app.moreader.update.ReleaseChecker
import app.moreader.update.UpdateController
import app.moreader.update.UpdateHttp
import app.moreader.update.UpdatePrefs
import app.moreader.work.SyncScheduler
import app.moreader.work.SystemDownloadScheduler
import app.moreader.work.UserInitiatedJobs
import app.moreader.work.WorkDownloadScheduler
import app.moreader.work.isAppVisible
import coil3.ImageLoader
import coil3.SingletonImageLoader
import coil3.disk.DiskCache
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineExceptionHandler
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.filter
import kotlinx.coroutines.flow.filterIsInstance
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.merge
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient
import okio.Path.Companion.toOkioPath
import java.io.IOException

private const val PAGE_CACHE_BYTES = 256L * 1024 * 1024
private const val RESTORE_PAUSE_MS = 60_000L

/** Hand-wired dependencies of the app (no DI framework: there are few of them). */
class AppContainer(
    private val context: Context,
    val crashes: CrashLog = CrashLog(context),
) {
    /**
     * Work that must outlive a screen: saving a position when the screen closes, listening time. An exception nobody
     * expected there is written to the crash reports, but does not end the app: whoever reads or listens has nothing to
     * do with it. An [Error] (out of memory, code that is missing) is not survived.
     */
    val appScope =
        CoroutineScope(
            SupervisorJob() + Dispatchers.Default +
                CoroutineExceptionHandler { _, e ->
                    val thread = Thread.currentThread()
                    if (e is Error) thread.uncaughtExceptionHandler?.uncaughtException(thread, e) else crashes.caught(e)
                },
        )

    private fun settingsFile(name: String) = ForgivingPreferences(preferencesFile(context, appScope, name))

    /** Runs [block] for its own sake: what nobody expected is written to the crash reports, and holds nothing else back. */
    private suspend fun quietly(block: suspend () -> Unit) {
        try {
            block()
        } catch (e: CancellationException) {
            throw e
        } catch (e: IOException) {
            Log.w("AppContainer", "the network or the disk failed, it is tried again later", e)
        } catch (e: Exception) {
            crashes.caught(e)
        }
    }

    /** For a collector that lives as long as the app: a value it stumbles over must not be the last it sees. */
    private suspend fun <T> Flow<T>.collectAll(each: suspend (T) -> Unit): Unit = collect { value -> quietly { each(value) } }

    /** A `moreader://invite` link the app was opened with, until a screen takes it (ADR 0021). */
    val pendingInvite = MutableStateFlow<String?>(null)

    val cleartextPolicy = CleartextPolicy()
    val authState = AuthState()

    /** Whether the server answers, as the requests themselves found out (ADR 0015). */
    val reachability = Reachability(appScope, probe = ::probeServer, otherNamesResolve = ::otherNamesResolve)

    /** Only for the wording of an unknown server name; github.com is where the app looks for its updates anyway. */
    private suspend fun otherNamesResolve(): Boolean =
        withContext(Dispatchers.IO) { runCatching { BoundedDns().lookup("github.com") }.isSuccess }

    private val lineUse = LineUse()

    val httpClient: OkHttpClient by lazy {
        HttpClientFactory.create(
            cleartextPolicy,
            authState,
            userAgent = "moreader-android/${BuildConfig.VERSION_NAME}",
            line = lineUse,
            reachability = { reachability },
        )
    }

    init {
        // Made in the background while the stored session is read: it starts Android's TLS and reads the certificates,
        // which would otherwise be done on the main thread before the first frame.
        appScope.launch { httpClient }
    }

    private suspend fun probeServer(): Boolean {
        val account = currentAccount() ?: return false
        account.api.info()
        return true
    }

    val database: MoreaderDatabase by lazy { MoreaderDatabase.create(context) }
    private val tokens: TokenStore by lazy {
        EncryptedTokenStore(
            preferencesFile(context, appScope, "secure_tokens"),
            AndroidKeystoreCipher(),
        )
    }

    val sessions: SessionManager by lazy {
        SessionManager(
            db = database,
            tokens = tokens,
            auth = authState,
            cleartext = cleartextPolicy,
            apiFactory = { MoreaderApi(it, httpClient) },
            scope = appScope,
            onWipe = ::clearLocalData,
            beforeSignOut = ::flushBeforeSignOut,
            onProblem = crashes::caught,
        )
    }

    /** The signed-in session as playback uses it (API, whose rows, which login), or null. */
    private fun currentPlaybackSession(): PlaybackSession? =
        (sessions.state.value as? SessionState.SignedIn)?.session?.let {
            val account = account(it)
            PlaybackSession(account.api, it.serverId, it.user.id, it.generation, account.progress, account.local, account.inStep)
        }

    /** What a repository does on a 401: end the session, unless a newer login has replaced [session] meanwhile. */
    fun unauthorizedHandler(session: ActiveSession): () -> Unit = { sessions.onUnauthorized(session.generation) }

    // ---- the outbox: requests that must reach the server eventually (phase 7), today listening time ----

    /** What was never sent because the server kept failing on it, until the user has been told. */
    val givenUp: GivenUp by lazy { GivenUp(database.journal()) }

    val outbox: Outbox by lazy { Outbox(database.outbox(), onGivenUp = { serverId, kind -> givenUp.add(serverId, kind) }) }

    /** Sends the outbox in the background: after a failure with backoff, and at once when the network returns. */
    val outboxRunner: OutboxRunner by lazy { OutboxRunner(outbox, appScope, ::outboxTarget) }

    val listeningOutbox: ListeningOutbox by lazy { ListeningOutbox(outbox, onQueued = { outboxRunner.kick() }) }

    // ---- time spent reading (ADR 0039 slice 3) ----

    private val readingOutbox: ReadingOutbox by lazy { ReadingOutbox(outbox, onQueued = { outboxRunner.kick() }) }

    private val paces by lazy { PrefsPaceStore(context.getSharedPreferences("reading_pace", Context.MODE_PRIVATE)) }

    /** A timer for the book [itemId] (`epub`, `pdf` or `comic`), or null where nothing is counted (a book of the phone). */
    fun readingTimer(
        itemId: Long,
        kind: String,
    ): ReadingTimer? {
        val session = (sessions.state.value as? SessionState.SignedIn)?.session ?: return null
        if (itemId <= 0) return null
        return ReadingTimer(kind, paces, send = { chunk ->
            appScope.launch { readingOutbox.enqueue(session.serverId, session.user.id, itemId, chunk) }
        })
    }

    private fun outboxTarget(): OutboxTarget? {
        val session = (sessions.state.value as? SessionState.SignedIn)?.session ?: return null
        val account = account(session)
        return OutboxTarget(
            serverId = session.serverId,
            userId = session.user.id,
            handlers = account.outboxHandlers() +
                mapOf(
                    ListeningOutbox.KIND to
                        ListeningOutbox.handler(account.api.listeningSink(), onUnauthorized = unauthorizedHandler(session)),
                    ReadingOutbox.KIND to ReadingOutbox.handler(account.api, onUnauthorized = unauthorizedHandler(session)),
                ),
            serverAnswers = {
                try {
                    probeServer()
                } catch (e: CancellationException) {
                    throw e
                } catch (_: Exception) {
                    false
                }
            },
        )
    }

    private fun AccountServices.outboxHandlers() =
        OutboxHandlers(
            api,
            db.personal(),
            db.visibility(),
            outbox,
            session.serverId,
            session.user.id,
            unauthorizedHandler(session),
            onLibrariesSent = { libraries.onSent() },
            onHiddenSent = hidden::onSent,
            onFolderCreated = { temporary, real ->
                folders.onCreated(temporary, real)
                lost?.onFolderCreated(temporary, real)
            },
            journal = db.journal(),
            onProgressSent = progress::onSent,
            transaction = ::inTransaction,
        ).all()

    private suspend fun inTransaction(block: suspend () -> Unit) = database.withTransaction { block() }

    // ---- the signed-in account's offline services (phase 7, ADR 0015) ----

    /** Whether "Wi-Fi only" allows a download on the current network (also through a VPN). */
    val networkPolicy by lazy { NetworkPolicy(AndroidNetworks(context)) }

    val downloadSettings: DownloadSettingsStore by lazy {
        DownloadSettingsStore(settingsFile("downloads"))
    }

    private val downloadScheduler by lazy {
        SystemDownloadScheduler(WorkDownloadScheduler(context), UserInitiatedJobs(context, appVisible = ::isAppVisible))
    }

    /** The clipping pictures of the Journal; cleared with the other images at sign-out. */
    val pictureCache = PictureCache()

    /** Which view of the Library comes back after a restart. */
    val viewStore: LibraryViewStore by lazy { PreferencesViewStore(context) }

    /** Light or dark on this device; the account's choice lands here (ADR 0025). */
    val appearance by lazy { AppearanceStore(context) }
    private val accountSettings by lazy {
        AccountSettingsStore(settingsFile("account_settings"))
    }

    /** What the readers and the player have open: its download is not removed under it. */
    val openBooks = OpenBooks()
    private val fetcher by lazy { FileFetcher(httpClient) }
    // ---- books from the phone (ADR 0024): the device's, not an account's ----

    val phoneBooks: PhoneBooks by lazy {
        PhoneBooks(context.filesDir, database, Media3AudioTags(context), isOpen = openBooks::isOpen)
    }

    val phoneImporter: PhoneImporter by lazy {
        PhoneImporter(
            scope = appScope,
            books = phoneBooks,
            settings = { downloadSettings.current() },
            otherBytes = { currentAccount()?.downloads?.usedBytes() ?: 0 },
            link = { currentAccount()?.phoneLinker },
            owner = { signedIn()?.let { PhoneOwner(it.serverId, it.user.id) } },
        )
    }

    private fun signedIn(): ActiveSession? = (sessions.state.value as? SessionState.SignedIn)?.session

    private val accountLock = Any()
    private var cachedAccount: AccountServices? = null

    /** The services of [session] (one set per login: a new login gets new ones, the old are dropped). */
    fun account(session: ActiveSession): AccountServices =
        synchronized(accountLock) {
            cachedAccount?.takeIf { it.session.generation == session.generation }
                ?: buildAccount(session).also { cachedAccount = it }
        }

    /** The account of the current login, or null when signed out. */
    fun currentAccount(): AccountServices? = (sessions.state.value as? SessionState.SignedIn)?.session?.let(::account)

    /** Like [currentAccount] but waits for the stored session to be read at start-up (background jobs start cold). */
    suspend fun awaitAccount(): AccountServices? {
        val state = sessions.state.first { it !is SessionState.Loading }
        return (state as? SessionState.SignedIn)?.session?.let(::account)
    }

    private fun buildAccount(session: ActiveSession): AccountServices {
        val api =
            MoreaderApi(
                session.baseUrl,
                httpClient,
                reachability = reachability,
                synced = { database.personal().syncState(session.serverId, session.user.id)?.changesSince ?: 0 },
                onRestored = ::syncAfterRestore,
            )
        val writer =
            SyncWriter(outbox, session.serverId, session.user.id, kickIn = { outboxRunner.kickIn(it) }, transaction = ::inTransaction) {
                outboxRunner.kick()
            }
        val onUnauthorized = unauthorizedHandler(session)
        val mappers = Mappers(session.serverId, api, app.moreader.data.api.ApiJson)
        val inStepStore =
            InStepStore(api, database.journal(), session.serverId, knownWork = { database.library().item(session.serverId, it)?.workId })
        lateinit var voice: VoiceStore
        val downloads =
            DownloadManager(
                filesDir = context.filesDir,
                db = database,
                api = api,
                fetcher = fetcher,
                serverId = session.serverId,
                userId = session.user.id,
                scheduler = downloadScheduler,
                settings = { downloadSettings.current() },
                onUnauthorized = onUnauthorized,
                isOpen = openBooks::isOpen,
                otherBytes = { phoneBooks.usedBytes() },
                deletedCopies = DownloadKeeper(phoneBooks, database, session.serverId, session.user.id),
                copiesDir = BookCache.dirFor(context.cacheDir, session.serverId),
                onComplete = { itemId, kind ->
                    // For reading and listening without a connection. A download without its map is a download.
                    if (kind == ItemKind.Epub.wire || kind == ItemKind.Audio.wire) {
                        runCatching {
                            inStepStore.refresh(itemId)
                            voice.keep(itemId)
                        }.onFailure { if (it is CancellationException) throw it }
                    }
                },
                onRemoved = { itemId ->
                    runCatching { voice.removed(itemId) }.onFailure { if (it is CancellationException) throw it }
                },
            )
        voice =
            VoiceStore(
                api = api,
                maps = inStepStore,
                downloaded = downloads::directory,
                folderOf = { DownloadLayout.itemDir(context.filesDir, session.serverId, session.user.id, it) },
            )
        val finished =
            FinishedDownloads(
                downloads,
                preference = { downloadSettings.current().afterFinish },
                remember = { downloadSettings.setAfterFinish(it) },
                phone = phoneBooks,
            )
        val libraries = LibraryVisibilityRepository(database.visibility(), writer, api)
        val settings =
            AccountSettingsRepository(
                api = api,
                store = accountSettings,
                writer = writer,
                device = AndroidDeviceSettings(context, appearance) { languagePrefs },
                waiting = {
                    database.outbox().all(session.serverId, session.user.id).any { it.kind == OutboxKinds.SETTINGS_PATCH }
                },
                onUnauthorized = onUnauthorized,
            )
        val filters =
            AccountLibraryFilters(settings, api, database, session.serverId, libraries, admin = session.user.role == Role.Admin)
        val lost = LostChanges(api, database, writer, givenUp)
        val sync =
            SyncRepository(
                api = api,
                db = database,
                serverId = session.serverId,
                userId = session.user.id,
                flushOutbox = { outboxRunner.drainNow(ignoreBackoff = true)?.waiting ?: 0 },
                afterResync = {
                    downloads.verifyAccess()
                    downloads.checkForUpdates()
                    // What there is to filter by went with the rest.
                    quietly { filters.refresh() }
                },
                // What fails here (the disk, say) must not hold the resync back.
                beforeResync = { quietly { downloads.checkDeleted() } },
                onUnauthorized = onUnauthorized,
                settings = settings,
                current = { sessions.isCurrent(session.generation) },
                lost = lost,
                onHiddenPages = { quietly { downloads.refreshHiddenPages(it) } },
                leaveItemsAfter = { known ->
                    // The covers and pages are kept by addresses with ids in them.
                    withContext(Dispatchers.IO) { clearPictures { quietly(it) } }
                    downloads.leaveItemsAfter(known)
                },
                isOpenAfter = { known -> openBooks.open.value.any { it > known } },
            )
        val phoneLinker =
            PhoneLinker(
                api = api,
                books = phoneBooks,
                downloads = downloads,
                db = database,
                writer = writer,
                fetcher = fetcher,
                scratch = context.cacheDir.resolve("phone_link"),
                isOpen = openBooks::isOpen,
                onUnauthorized = onUnauthorized,
                stillSignedIn = { sessions.isCurrent(session.generation) },
            )
        val progress =
            ProgressStore(
                api,
                database.personal(),
                writer,
                PositionRule(api, database.journal(), session.serverId),
                reachability,
                onUnauthorized = onUnauthorized,
            )
        val recentFiles = RecentFiles()
        return AccountServices(
            session = session,
            api = api,
            db = database,
            writer = writer,
            progress = progress,
            inStep = InStepOffers(inStepStore, progress::get),
            voice = voice,
            recentFiles = recentFiles,
            ahead = continueAhead(session, api, progress, downloads, recentFiles),
            nextVolume =
                NextVolumeAhead(
                    api = api,
                    settings = comicSettings,
                    allowed = { reachability.online.value && networkPolicy.unmetered() && !context.savesDataOrPower() },
                    onPhone = { downloads.directory(it) != null },
                    fetch = { pageImageLoader.enqueue(imageToDisk(context, it)) },
                ),
            shelf = ShelfRepository(database.personal(), writer, onFinishedChanged = finished::onFinishedChanged),
            hidden = HiddenRepository(database.personal(), writer),
            folders = FolderRepository(database.personal(), database.library(), writer, api, mappers),
            bookmarks = BookmarkRepository(database.personal(), writer),
            downloads = downloads,
            finished = finished,
            sync = sync,
            lost = lost,
            mappers = mappers,
            annotations = AnnotationRepository(database.personal(), writer),
            exporter =
                AnnotationExporter(
                    api,
                    context.cacheDir,
                    flush = { outboxRunner.drainNow(ignoreBackoff = true) },
                    phoneNotes = { itemId ->
                        phoneBooks.get(itemId)?.let { book ->
                            val marks = AnnotationRepository(database.personal(), writer).list(itemId)
                            PhoneNotes(book.title, book.author, marks)
                        }
                    },
                ),
            libraries = libraries,
            journal =
                JournalRepository(
                    database,
                    session.serverId,
                    api,
                    mappers,
                    writer,
                    context.cacheDir,
                    flush = { outboxRunner.drainNow(ignoreBackoff = true) },
                    onUnauthorized = onUnauthorized,
                ),
            clippings = ClippingRepository(database, writer, session.user.id, api),
            words =
                WordRepository(
                    database,
                    session.serverId,
                    api,
                    writer,
                    context.cacheDir,
                    wanted = { settings.current()?.keepWords != false },
                    flush = { outboxRunner.drainNow(ignoreBackoff = true) },
                    onUnauthorized = onUnauthorized,
                ),
            fonts =
                FontRepository(
                    FontRepository.dir(context.filesDir, session.serverId, session.user.id),
                    api,
                    database.journal(),
                    session.serverId,
                    onUnauthorized,
                ),
            local = DownloadsAndPhoneBooks(downloads, phoneBooks),
            phoneLinker = phoneLinker,
            phoneBooks = phoneBooks,
            localBooks =
                LocalBooks(
                    database,
                    session.serverId,
                    session.user.id,
                    toModel = { mappers.toModel(it) },
                    coverOf = { id ->
                        downloads.coverFile(id)?.let {
                            android.net.Uri
                                .fromFile(it)
                                .toString()
                        }
                    },
                    phoneCoverOf = { id ->
                        phoneBooks.coverFile(id)?.let {
                            android.net.Uri
                                .fromFile(it)
                                .toString()
                        }
                    },
                    booksDir = BookCache.dirFor(context.cacheDir, session.serverId),
                ),
            settings = settings,
            filters = filters,
        )
    }

    /** One for a start of the app, whoever signs in: it holds the limits. */
    private val aheadLine by lazy { AheadLine(httpClient.forTransfers().forImages()) }
    private val preparedPages by lazy { PreparedPages(settingsFile("prepared_pages")) }
    private val startedAt = System.currentTimeMillis()

    private fun continueAhead(
        session: ActiveSession,
        api: MoreaderApi,
        progress: ProgressStore,
        downloads: DownloadManager,
        recentFiles: RecentFiles,
    ) = ContinueAhead(
        context = context,
        api = api,
        progress = progress,
        settings = comicSettings,
        recentFiles = recentFiles,
        prepared = preparedPages,
        line = aheadLine,
        readersLoader = { pageImageLoader },
        onPhone = { itemId, kind ->
            val books = BookCache.dirFor(context.cacheDir, session.serverId)
            downloads.directory(itemId) != null ||
                (kind != ItemKind.Comic && withContext(Dispatchers.IO) { itemId in BookCache.items(books) })
        },
        conditions =
            AheadConditions(
                allowed = { reachability.online.value && networkPolicy.unmetered() && !context.savesDataOrPower() },
                changes = merge(networkPolicy.changes(), reachability.online.map {}),
                busy = { lineUse.busy },
                synced = {
                    val last = database.personal().syncState(session.serverId, session.user.id)?.lastSyncAt ?: 0
                    last >= startedAt || syncSoon() is SyncResult.Done
                },
            ),
    )

    private val syncs = SyncRuns(appScope, round = ::syncRound)

    @Volatile
    private var restoreHeardAt = 0L

    /**
     * The server refused a write because it was restored from an older copy (ADR 0038): the sync deals with it. Once a
     * minute at most, for one that cannot go through now sends the waiting changes again and is refused again.
     */
    private fun syncAfterRestore() {
        val now = SystemClock.elapsedRealtime()
        if (restoreHeardAt != 0L && now - restoreHeardAt < RESTORE_PAUSE_MS) return
        restoreHeardAt = now
        appScope.launch { syncSoon() }
    }

    /** Pulls the server's changes now (sign-in, app start, pull to refresh, a book that opens). */
    suspend fun syncNow(): SyncResult? = syncs.now()

    /** The same when there is only a hint of news: the network came back, the periodic job. */
    suspend fun syncSoon(): SyncResult? = syncs.unlessJustDone()

    /**
     * If the server cannot be reached a WorkManager job is queued that runs when there is a network, even if the process
     * is gone by then.
     */
    private suspend fun syncRound(): SyncResult? {
        val account = currentAccount() ?: return null
        val result = timed({ "sync" }) { account.sync.sync() }
        if (result is SyncResult.Offline) {
            runCatching { SyncScheduler.onceWhenOnline(context) }
        } else {
            // Books this account added offline, or whose link was cut short, when new books are looked up (ADR 0024).
            // Books the server deleted become books of the phone, and those it has again its own (ADR 0030).
            quietly { account.downloads.checkDeleted() }
            // Fonts added on another device are there offline too.
            quietly { account.fonts.refresh() }
            quietly { account.phoneLinker?.checkPending { downloadSettings.current().checkPhoneBooks } }
        }
        return result
    }

    /**
     * Sign-out, before the token goes: stops the player (its last position and listening time are sent) and
     * sends what the outbox still holds.
     */
    private suspend fun flushBeforeSignOut() {
        stopReadingAloud()
        // Whatever becomes of the player, what waits is sent: it is wiped after this.
        quietly { if (playbackCreated) playback.closeAndFlush() }
        outboxRunner.drainNow(ignoreBackoff = true)
    }

    @Volatile
    private var playbackCreated = false

    /** The audiobook "play" resumes when the app is not running. */
    val resumeStore by lazy { ResumeStore(context) }

    val playerPrefs by lazy { PlayerPrefsStore(settingsFile("player")) }

    val playback: PlaybackManager by lazy {
        playbackCreated = true
        PlaybackManager(
            context = context,
            appScope = appScope,
            sessionProvider = ::currentPlaybackSession,
            httpClient = httpClient,
            prefsStore = playerPrefs,
            listeningOutbox = listeningOutbox,
            onUnauthorized = sessions::onUnauthorized,
            keepService = { sessionRouter.speaking },
            playerDao = database.player(),
            shake = AccelerometerShake(context),
            resumeStore = resumeStore,
        ).also { player ->
            // The loaded book counts as open: its download stays until the player closes it.
            appScope.launch {
                player.state
                    .map { it.itemId }
                    .distinctUntilChanged()
                    .collectAll { openBooks.player(it) }
            }
        }
    }

    // ---- read aloud (ADR 0020) ----

    /** Whose turn the media session is: the audiobook player's or reading aloud's. */
    val sessionRouter: SessionRouter by lazy {
        SessionRouter(
            startService = {
                // Refused from the background on a recent Android: the voice goes on, the notification waits.
                runCatching { context.startService(Intent(context, PlaybackService::class.java)) }
            },
            stopService = { context.stopService(Intent(context, PlaybackService::class.java)) },
            audiobookLoaded = { playbackCreated && playback.state.value.itemId != null },
        )
    }

    @Volatile
    private var readAloudCreated = false

    val readAloud: ReadAloudController by lazy {
        readAloudCreated = true
        ReadAloudController(
            scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate),
            audiobook = { playback },
            router = sessionRouter,
            savedSpeed = { languagePrefs.speechSpeed() },
            saveSpeed = { languagePrefs.setSpeechSpeed(it) },
        )
    }

    private suspend fun stopReadingAloud() {
        if (readAloudCreated) withContext(Dispatchers.Main.immediate) { readAloud.stop() }
    }

    // ---- dictionaries and translation (ADR 0007) ----

    /** Dictionaries and models asked for that are not there yet (they wait for Wi-Fi, or lost the network). */
    private val pendingPacks: PendingPacks by lazy {
        StoredPendingPacks(settingsFile("pending_packs"))
    }

    /** Starts those again: at app start and when a network returns. The downloads check the Wi-Fi rule. */
    private suspend fun resumeLanguageDownloads() {
        if (pendingPacks.all().isEmpty()) return
        val account = awaitAccount() ?: return
        languages.downloads.resume(account.api, unauthorizedHandler(account.session))
    }

    val languagePrefs: LanguagePrefs by lazy {
        LanguagePrefs(settingsFile("languages"))
    }

    private val dictionaries by lazy { LocalDictionaries(DictionaryFiles.dir(context.filesDir)) }

    val languages: LanguageServices by lazy {
        val translator = MlKitTranslator(context)
        val downloads =
            LanguageDownloads(
                appScope,
                dictionaries,
                translator,
                pendingPacks,
                networkAllowed = { networkPolicy.allows(wifiOnly = downloadSettings.current().wifiOnly) },
            )
        languagesCreated = true
        LanguageServices(dictionaries, downloads, translator, languagePrefs)
    }

    @Volatile
    private var languagesCreated = false

    val comicSettings: ComicSettingsStore by lazy {
        ComicSettingsStore(settingsFile("comic_settings"))
    }

    /**
     * Comic pages: the app's client (bearer token, cleartext guard) and a disk cache of its own, so a
     * long read does not push the covers out of the shared one.
     */
    val pageImageLoader: ImageLoader by lazy {
        ImageLoader
            .Builder(context)
            // A large page on a slow link takes longer than a list.
            .components { add(imagesFrom { httpClient.forTransfers().forImages() }) }
            .memoryCache(ImageMemory.pages(context))
            .diskCache {
                DiskCache
                    .Builder()
                    .directory(context.cacheDir.resolve("comic_pages").toOkioPath())
                    .maxSizeBytes(PAGE_CACHE_BYTES)
                    .build()
            }.build()
    }

    // ---- in-app updates (the app is side-loaded) ----

    val updates: UpdateController by lazy {
        val http = UpdateHttp(httpClient)
        UpdateController(
            scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate),
            checker = ReleaseChecker(http, BuildConfig.VERSION_NAME, Build.SUPPORTED_ABIS.toList()),
            downloader = ApkDownloader(http),
            packages = AndroidPackageInfos(context),
            installer = PackageInstallerApkInstaller(context),
            prefs = UpdatePrefs(settingsFile("updates")),
            directory = context.cacheDir.resolve("updates"),
            currentVersion = BuildConfig.VERSION_NAME,
        )
    }

    init {
        appScope.launch { sessions.restore() }
        appScope.launch(Dispatchers.IO) { crashes.collectExits() }
        appScope.launch { phoneBooks.recover() }
        // Signing out (or a revoked session) stops the player and drops what was cached for the account;
        // signing in (or restoring) sends what an earlier run left in the outbox.
        appScope.launch {
            sessions.state.collectAll { state ->
                if (state is SessionState.SignedIn) {
                    outboxRunner.start()
                    outboxRunner.kick(ignoreBackoff = true)
                    runCatching { SyncScheduler.periodic(context) }
                    appScope.launch { syncNow() }
                    appScope.launch { runCatching { currentAccount()?.downloads?.repair() } }
                    appScope.launch { runCatching { resumeLanguageDownloads() } }
                } else {
                    reachability.reset()
                    if (state is SessionState.SignedOut) runCatching { SyncScheduler.cancelAll(context) }
                    stopReadingAloud()
                    if (playbackCreated) withContext(Dispatchers.Main) { playback.close() }
                }
            }
        }
        watchNetwork()
        watchWifi()
        // Back again: what waits goes out and what changed comes in.
        appScope.launch {
            reachability.recoveries.filter { it > 0 }.collectAll {
                outboxRunner.kick(ignoreBackoff = true)
                syncSoon()
            }
        }
        // Opening a download is noted, and closing one removes it if that was asked for while it was open.
        appScope.launch { openBooks.follow(crashes::caught) { currentAccount()?.downloads } }
        appScope.launch { followPhoneBooks() }
        appScope.launch { openBooks.open.collect { open -> quietly { currentAccount()?.ahead?.opened(open) } } }
    }

    /** As [follow] does for downloads: when a book from the phone was opened, and its removal when it closes. */
    private suspend fun followPhoneBooks() {
        var before = emptySet<Long>()
        openBooks.open.collect { now ->
            val was = before
            before = now
            quietly {
                for (id in (now - was).filter(PhoneIds::isPhone)) phoneBooks.markOpened(id)
                if ((was - now).any(PhoneIds::isPhone)) phoneBooks.removePending()
            }
        }
    }

    /** Downloads waiting for Wi-Fi start as soon as it is there, while the process lives (else the periodic job). */
    private fun watchWifi() {
        appScope.launch {
            combine(networkPolicy.changes(), sessions.state) { _, state ->
                state is SessionState.SignedIn && networkPolicy.allows(wifiOnly = true)
            }.distinctUntilChanged()
                .filter { it }
                .collect {
                    runCatching { currentAccount()?.downloads?.resumeWaiting(networkPolicy) }
                    runCatching { resumeLanguageDownloads() }
                }
        }
    }

    /** When a network becomes available, the outbox is tried at once, whatever its backoff says. */
    private fun watchNetwork() {
        try {
            context.getSystemService(ConnectivityManager::class.java)?.registerDefaultNetworkCallback(
                object : ConnectivityManager.NetworkCallback() {
                    override fun onLinkPropertiesChanged(
                        network: Network,
                        linkProperties: LinkProperties,
                    ) = reachability.retryNow() // new DNS servers or routes: try again

                    override fun onAvailable(network: Network) {
                        // The system's flags decide nothing: they are only a reason to ask the server again.
                        reachability.retryNow()
                        if (sessions.state.value is SessionState.SignedIn) {
                            outboxRunner.kick(ignoreBackoff = true)
                            appScope.launch { syncSoon() }
                            appScope.launch { runCatching { resumeLanguageDownloads() } }
                        }
                    }
                },
            )
        } catch (_: RuntimeException) {
            // No connectivity service (or too many callbacks): the backoff timer still retries.
        }
    }

    /** The reader's look, one set for every book on this device. */
    val readerPrefs: ReaderPrefsStore by lazy {
        DataStoreReaderPrefsStore(settingsFile("reader_prefs"))
    }

    /** Books are downloaded with [httpClient] into the cache, and the reader opens those local files (ADR 0013). */
    fun bookRepository(session: ActiveSession): BookRepository {
        val account = account(session)
        return BookRepository(
            api = account.api,
            booksDir = BookCache.dirFor(context.cacheDir, session.serverId),
            onUnauthorized = unauthorizedHandler(session),
            downloads = account.local,
            progress = account.progress,
            signedIn = { sessions.isCurrent(session.generation) },
            recentFiles = account.recentFiles,
        )
    }

    fun libraryRepository(session: ActiveSession): LibraryRepository {
        val account = account(session)
        return LibraryRepository(
            session = session,
            api = account.api,
            db = database,
            onUnauthorized = unauthorizedHandler(session),
            progress = account.progress,
            reachability = reachability,
            downloads = account.downloads,
            booksDir = BookCache.dirFor(context.cacheDir, session.serverId),
            recentFiles = account.recentFiles,
        )
    }

    /** The covers, pages and clipping pictures, in memory and on the disk; [each] runs a step that may fail. */
    private suspend fun clearPictures(each: suspend (step: suspend () -> Unit) -> Unit) {
        val loader = SingletonImageLoader.get(context)
        loader.memoryCache?.clear()
        pictureCache.clear()
        pageImageLoader.memoryCache?.clear()
        each { loader.diskCache?.clear() }
        each { pageImageLoader.diskCache?.clear() }
        each { preparedPages.clear() }
    }

    /**
     * Everything of the account that lives outside Room, removed when a session ends (sign-out, revoked token):
     * the cover and comic page caches (memory and disk), every downloaded book (`cacheDir/books`, of every server:
     * the next user of this device must not be served them, not even offline) and the comic reader settings,
     * which are keyed by series and work ids of the old account. The device-wide look of the readers and
     * the player's speed stay.
     */
    suspend fun clearLocalData() =
        withContext(Dispatchers.IO) {
            val problems = mutableListOf<Exception>()

            // Each for itself: one that fails (a full phone) must not leave the rest to the next user.
            suspend fun clear(step: suspend () -> Unit) {
                try {
                    step()
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    problems += e
                }
            }
            // What is still fetched ahead would come after the clear.
            clear { synchronized(accountLock) { cachedAccount }?.ahead?.close() }
            clearPictures { clear(it) }
            clear { BookCache.clear(context.cacheDir) }
            clear { CarCovers.clear(context) }
            resumeStore.clear()
            // Downloads belong to the account: every one of every server and user goes (the files and their jobs).
            clear { downloadScheduler.cancelAll() }
            // Cancelling a job does not wait for it: a transfer still running would write files again after the clear.
            clear { synchronized(accountLock) { cachedAccount }?.downloads?.close() }
            clear { DownloadLayout.clear(context.filesDir) }
            clear { FontRepository.clear(context.filesDir) }
            clear { comicSettings.clear() }
            clear { accountSettings.clear() }
            // The dictionaries came with this login, and the exports are its notes.
            clear { if (languagesCreated) languages.downloads.cancelAll() }
            clear { pendingPacks.clear() }
            // The account's light or dark must not be the next one's.
            appearance.set(AppAppearance.System)
            clear { dictionaries.clear() }
            clear { AnnotationExporter.clear(context.cacheDir) }
            // A message in them can name the server or a file.
            crashes.clear()
            problems.forEach(crashes::caught)
        }
}
