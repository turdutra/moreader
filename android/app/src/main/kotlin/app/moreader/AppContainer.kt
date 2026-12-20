package app.moreader

import android.content.Context
import androidx.datastore.preferences.core.PreferenceDataStoreFactory
import androidx.datastore.preferences.preferencesDataStoreFile
import app.moreader.data.api.MoreaderApi
import app.moreader.data.auth.AndroidKeystoreCipher
import app.moreader.data.auth.EncryptedTokenStore
import app.moreader.data.auth.TokenStore
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.net.AuthState
import app.moreader.data.net.CleartextPolicy
import app.moreader.data.net.HttpClientFactory
import app.moreader.data.repo.ActiveSession
import app.moreader.data.repo.LibraryRepository
import app.moreader.data.repo.SessionManager
import coil3.SingletonImageLoader
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient

/** Hand-wired dependencies of the app (no DI framework: there are few of them). */
class AppContainer(
    private val context: Context,
) {
    private val appScope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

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

    init {
        appScope.launch { sessions.restore() }
    }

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
        }
}
