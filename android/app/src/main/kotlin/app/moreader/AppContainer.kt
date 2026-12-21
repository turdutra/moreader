package app.moreader

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import androidx.datastore.preferences.core.PreferenceDataStoreFactory
import androidx.datastore.preferences.preferencesDataStoreFile
import app.moreader.audio.ListeningOutbox
import app.moreader.audio.PlaybackManager
import app.moreader.audio.PlaybackSession
import app.moreader.audio.PlayerPrefsStore
import app.moreader.audio.listeningSink
import app.moreader.comic.ComicSettingsStore
import app.moreader.data.api.MoreaderApi
import app.moreader.data.auth.AndroidKeystoreCipher
import app.moreader.data.auth.EncryptedTokenStore
import app.moreader.data.auth.TokenStore
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.net.AuthState
import app.moreader.data.net.CleartextPolicy
import app.moreader.data.net.HttpClientFactory
import app.moreader.data.outbox.Outbox
import app.moreader.data.outbox.OutboxRunner
import app.moreader.data.outbox.OutboxTarget
import app.moreader.data.repo.ActiveSession
import app.moreader.data.repo.BookCache
import app.moreader.data.repo.BookRepository
import app.moreader.data.repo.LibraryRepository
import app.moreader.data.repo.SessionManager
import app.moreader.data.repo.SessionState
import app.moreader.feature.reader.prefs.DataStoreReaderPrefsStore
import app.moreader.feature.reader.prefs.ReaderPrefsStore
import coil3.ImageLoader
import coil3.SingletonImageLoader
import coil3.disk.DiskCache
import coil3.network.okhttp.OkHttpNetworkFetcherFactory
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient
import okio.Path.Companion.toOkioPath

private const val PAGE_CACHE_BYTES = 256L * 1024 * 1024

/** Hand-wired dependencies of the app (no DI framework: there are few of them). */
class AppContainer(
    private val context: Context,
) {
    /** Work that must outlive a screen: saving a position when the screen closes, listening time. */
    val appScope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    val cleartextPolicy = CleartextPolicy()
    val authState = AuthState()
    val httpClient: OkHttpClient =
        HttpClientFactory.create(
            cleartextPolicy,
            authState,
            userAgent = "moreader-android/${BuildConfig.VERSION_NAME}",
        )
    val database: MoreaderDatabase by lazy { MoreaderDatabase.create(context) }
    private val tokens: TokenStore by lazy {
        EncryptedTokenStore(
            PreferenceDataStoreFactory.create(scope = appScope) { context.preferencesDataStoreFile("secure_tokens") },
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
        )
    }

    /** The signed-in session as playback uses it (API, whose rows, which login), or null. */
    private fun currentPlaybackSession(): PlaybackSession? =
        (sessions.state.value as? SessionState.SignedIn)?.session?.let {
            PlaybackSession(MoreaderApi(it.baseUrl, httpClient), it.serverId, it.user.id, it.generation)
        }

    /** What a repository does on a 401: end the session, unless a newer login has replaced [session] meanwhile. */
    fun unauthorizedHandler(session: ActiveSession): () -> Unit = { sessions.onUnauthorized(session.generation) }

    // ---- the outbox: requests that must reach the server eventually (phase 7), today listening time ----

    val outbox: Outbox by lazy { Outbox(database.outbox()) }

    /** Sends the outbox in the background: after a failure with backoff, and at once when the network returns. */
    val outboxRunner: OutboxRunner by lazy { OutboxRunner(outbox, appScope, ::outboxTarget) }

    val listeningOutbox: ListeningOutbox by lazy { ListeningOutbox(outbox, onQueued = { outboxRunner.kick() }) }

    private fun outboxTarget(): OutboxTarget? {
        val session = (sessions.state.value as? SessionState.SignedIn)?.session ?: return null
        val api = MoreaderApi(session.baseUrl, httpClient)
        return OutboxTarget(
            serverId = session.serverId,
            userId = session.user.id,
            handlers = mapOf(
                ListeningOutbox.KIND to ListeningOutbox.handler(api.listeningSink(), onUnauthorized = unauthorizedHandler(session)),
            ),
        )
    }

    /**
     * Sign-out, before the token goes: stops the player (its last position and listening time are sent) and
     * sends what the outbox still holds.
     */
    private suspend fun flushBeforeSignOut() {
        if (playbackCreated) playback.closeAndFlush()
        outboxRunner.drainNow(ignoreBackoff = true)
    }

    @Volatile
    private var playbackCreated = false

    val playback: PlaybackManager by lazy {
        playbackCreated = true
        PlaybackManager(
            context = context,
            appScope = appScope,
            sessionProvider = ::currentPlaybackSession,
            httpClient = httpClient,
            prefsStore = PlayerPrefsStore(
                PreferenceDataStoreFactory.create(scope = appScope) { context.preferencesDataStoreFile("player") },
            ),
            listeningOutbox = listeningOutbox,
            onUnauthorized = sessions::onUnauthorized,
        )
    }

    val comicSettings: ComicSettingsStore by lazy {
        ComicSettingsStore(PreferenceDataStoreFactory.create(scope = appScope) { context.preferencesDataStoreFile("comic_settings") })
    }

    /**
     * Comic pages: the app's client (bearer token, cleartext guard) and a disk cache of its own, so a
     * long read does not push the covers out of the shared one.
     */
    val pageImageLoader: ImageLoader by lazy {
        ImageLoader
            .Builder(context)
            .components { add(OkHttpNetworkFetcherFactory(callFactory = { httpClient })) }
            .memoryCache(ImageMemory.pages(context))
            .diskCache {
                DiskCache
                    .Builder()
                    .directory(context.cacheDir.resolve("comic_pages").toOkioPath())
                    .maxSizeBytes(PAGE_CACHE_BYTES)
                    .build()
            }.build()
    }

    init {
        appScope.launch { sessions.restore() }
        // Signing out (or a revoked session) stops the player and drops what was cached for the account;
        // signing in (or restoring) sends what an earlier run left in the outbox.
        appScope.launch {
            sessions.state.collect { state ->
                if (state is SessionState.SignedIn) {
                    outboxRunner.start()
                    outboxRunner.kick(ignoreBackoff = true)
                } else {
                    withContext(Dispatchers.Main) { if (playbackCreated) playback.close() }
                }
            }
        }
        watchNetwork()
    }

    /** When a network becomes available, the outbox is tried at once, whatever its backoff says. */
    private fun watchNetwork() {
        try {
            context.getSystemService(ConnectivityManager::class.java)?.registerDefaultNetworkCallback(
                object : ConnectivityManager.NetworkCallback() {
                    override fun onAvailable(network: Network) {
                        if (sessions.state.value is SessionState.SignedIn) outboxRunner.kick(ignoreBackoff = true)
                    }
                },
            )
        } catch (_: RuntimeException) {
            // No connectivity service (or too many callbacks): the backoff timer still retries.
        }
    }

    /** The reader's look, one set for every book on this device. */
    val readerPrefs: ReaderPrefsStore by lazy {
        DataStoreReaderPrefsStore(
            PreferenceDataStoreFactory.create(scope = appScope) { context.preferencesDataStoreFile("reader_prefs") },
        )
    }

    /** Books are downloaded with [httpClient] into the cache, and the reader opens those local files (ADR 0013). */
    fun bookRepository(session: ActiveSession) =
        BookRepository(
            api = MoreaderApi(session.baseUrl, httpClient),
            booksDir = BookCache.dirFor(context.cacheDir, session.serverId),
            onUnauthorized = unauthorizedHandler(session),
        )

    fun libraryRepository(session: ActiveSession) =
        LibraryRepository(
            session = session,
            api = MoreaderApi(session.baseUrl, httpClient),
            db = database,
            onUnauthorized = unauthorizedHandler(session),
        )

    /**
     * Everything of the account that lives outside Room, removed when a session ends (sign-out, revoked token):
     * the cover and comic page caches (memory and disk), every downloaded book (`cacheDir/books`, of every server:
     * the next user of this device must not be served them, not even offline) and the comic reader settings,
     * which are keyed by series and work ids of the old account. The device-wide look of the readers and
     * the player's speed stay.
     */
    suspend fun clearLocalData() =
        withContext(Dispatchers.IO) {
            val loader = SingletonImageLoader.get(context)
            loader.memoryCache?.clear()
            loader.diskCache?.clear()
            pageImageLoader.memoryCache?.clear()
            pageImageLoader.diskCache?.clear()
            BookCache.clear(context.cacheDir)
            comicSettings.clear()
        }
}
