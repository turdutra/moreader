package app.moreader

import android.content.Context
import androidx.datastore.preferences.core.PreferenceDataStoreFactory
import androidx.datastore.preferences.preferencesDataStoreFile
import app.moreader.audio.PlaybackManager
import app.moreader.audio.PlayerPrefsStore
import app.moreader.comic.ComicSettingsStore
import app.moreader.data.api.MoreaderApi
import app.moreader.data.auth.AndroidKeystoreCipher
import app.moreader.data.auth.EncryptedTokenStore
import app.moreader.data.auth.TokenStore
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.net.AuthState
import app.moreader.data.net.CleartextPolicy
import app.moreader.data.net.HttpClientFactory
import app.moreader.data.repo.ActiveSession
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
import java.io.File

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
            onWipe = ::clearImageCaches,
        )
    }

    /** The API of the signed-in server, or null when nobody is signed in. */
    fun currentApi(): MoreaderApi? = (sessions.state.value as? SessionState.SignedIn)?.let { MoreaderApi(it.session.baseUrl, httpClient) }

    @Volatile
    private var playbackCreated = false

    val playback: PlaybackManager by lazy {
        playbackCreated = true
        PlaybackManager(
            context = context,
            appScope = appScope,
            apiProvider = ::currentApi,
            httpClient = httpClient,
            prefsStore = PlayerPrefsStore(
                PreferenceDataStoreFactory.create(scope = appScope) { context.preferencesDataStoreFile("player") },
            ),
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
        // Signing out (or a revoked session) stops the player and drops what was cached for the account.
        appScope.launch {
            sessions.state.collect { state ->
                if (state !is SessionState.SignedIn) withContext(Dispatchers.Main) { if (playbackCreated) playback.close() }
            }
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
            booksDir = File(context.cacheDir, "books/${session.serverId}"),
            onUnauthorized = sessions::onUnauthorized,
        )

    fun libraryRepository(session: ActiveSession) =
        LibraryRepository(
            session = session,
            api = MoreaderApi(session.baseUrl, httpClient),
            db = database,
            onUnauthorized = sessions::onUnauthorized,
        )

    private suspend fun clearImageCaches() =
        withContext(Dispatchers.IO) {
            val loader = SingletonImageLoader.get(context)
            loader.memoryCache?.clear()
            loader.diskCache?.clear()
            pageImageLoader.memoryCache?.clear()
            pageImageLoader.diskCache?.clear()
        }
}
