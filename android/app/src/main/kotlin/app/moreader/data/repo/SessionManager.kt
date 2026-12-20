package app.moreader.data.repo

import app.moreader.data.api.ApiException
import app.moreader.data.api.MoreaderApi
import app.moreader.data.api.ServerInfoDto
import app.moreader.data.auth.TokenStore
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.db.ServerEntity
import app.moreader.data.db.SessionEntity
import app.moreader.data.model.Role
import app.moreader.data.model.ServerRecord
import app.moreader.data.model.UserInfo
import app.moreader.data.net.AuthState
import app.moreader.data.net.CleartextPolicy
import app.moreader.data.net.ServerUrl
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import java.io.IOException

data class ActiveSession(
    val serverId: Long,
    val serverName: String,
    val baseUrl: HttpUrl,
    val user: UserInfo,
    val deviceName: String,
    /** When this login happened: tells one sign-in from the next (screens keyed on it start fresh). */
    val signedInAt: Long = 0,
)

sealed interface SessionState {
    /** The stored session is being read at start-up. */
    data object Loading : SessionState

    /**
     * @property sessionEnded the server rejected the token (revoked or expired), not a user's sign-out
     * @property serverNotNotified the user signed out while the server was unreachable, so the token
     *   may still be valid there
     */
    data class SignedOut(
        val lastServer: ServerRecord?,
        val sessionEnded: Boolean = false,
        val serverNotNotified: Boolean = false,
        /** When the session ended: the onboarding screens of one sign-out are not those of the next. */
        val since: Long = 0,
    ) : SessionState

    data class SignedIn(
        val session: ActiveSession,
    ) : SessionState
}

enum class SignOutResult {
    /** The server revoked this device's token and everything local is wiped. */
    Complete,

    /** Everything local is wiped, but the server could not be told: revoke the device in the web UI. */
    ServerNotNotified,
}

/**
 * The server URL, the login and the token. Owns the one active session of the app:
 * state in Room, the token in the [TokenStore], and what the HTTP client sends in [AuthState].
 */
class SessionManager(
    private val db: MoreaderDatabase,
    private val tokens: TokenStore,
    private val auth: AuthState,
    private val cleartext: CleartextPolicy,
    private val apiFactory: (HttpUrl) -> MoreaderApi,
    private val scope: CoroutineScope,
    /** Clears caches outside Room (images) when a session ends. */
    private val onWipe: suspend () -> Unit = {},
    private val clock: () -> Long = System::currentTimeMillis,
) {
    private val mutex = Mutex()
    private val _state = MutableStateFlow<SessionState>(SessionState.Loading)
    val state: StateFlow<SessionState> = _state

    /** Reads the stored session. Call once at start-up, before any request. */
    suspend fun restore() =
        mutex.withLock {
            // Load the confirmed cleartext hosts first: until then the HTTP client allows https only.
            cleartext.replaceAll(
                db
                    .servers()
                    .cleartextUrls()
                    .mapNotNull { it.toHttpUrlOrNull() }
                    .map(ServerUrl::hostKey),
            )
            val stored = db.sessions().current()
            val server = stored?.let { db.servers().byId(it.serverId) }
            // An unreadable token store (I/O error, Keystore trouble) means signed out, not a stuck splash screen.
            val token = stored?.let {
                runCatching { tokens.load(it.serverId) }
                    .onFailure { e ->
                        if (e is CancellationException) throw e
                    }.getOrNull()
            }
            if (stored != null && server != null && token != null) {
                _state.value = SessionState.SignedIn(activate(server, stored, token))
            } else {
                if (stored != null) db.sessions().deleteAll()
                _state.value = SessionState.SignedOut(db.servers().lastUsed()?.toRecord(), since = clock())
            }
        }

    /** Has the user already confirmed plain http:// for this host and port? */
    fun isCleartextConfirmed(url: HttpUrl): Boolean = url.isHttps || cleartext.isAllowed(url)

    /**
     * Asks `GET /info`. For an `http://` URL [cleartextConfirmed] must be true (the user said yes
     * in the dialog) or the host must have been confirmed before.
     */
    suspend fun checkServer(
        url: HttpUrl,
        cleartextConfirmed: Boolean,
    ): ServerInfoDto {
        if (!url.isHttps) {
            require(cleartextConfirmed || cleartext.isAllowed(url)) { "cleartext not confirmed" }
            cleartext.allow(ServerUrl.hostKey(url))
        }
        return apiFactory(url).info()
    }

    /** Signs in and stores the server, the user and the token. */
    suspend fun login(
        url: HttpUrl,
        info: ServerInfoDto,
        username: String,
        password: String,
        deviceName: String,
    ) {
        val api = apiFactory(url)
        val response = api.login(username, password, deviceName.ifBlank { null })
        try {
            mutex.withLock {
                val now = clock()
                val serverId = db.servers().save(url.toString(), info.name, info.version, !url.isHttps, now)
                tokens.save(serverId, response.token)
                val session =
                    SessionEntity(
                        serverId,
                        response.user.id,
                        response.user.username,
                        response.user.role.wire,
                        deviceName,
                        now,
                    )
                db.sessions().upsert(session)
                _state.value = SessionState.SignedIn(activate(db.servers().byId(serverId)!!, session, response.token))
            }
        } catch (e: Exception) {
            // The server created a session but it could not be stored: do not leave it dangling.
            runCatching { revokeRemote(url, response.token) }
            throw e
        }
    }

    suspend fun signOut(): SignOutResult {
        val session = (_state.value as? SessionState.SignedIn)?.session ?: return SignOutResult.Complete
        val notified =
            try {
                apiFactory(session.baseUrl).logout()
                true
            } catch (e: ApiException) {
                e.isUnauthorized // already invalid on the server: nothing left to revoke
            } catch (_: IOException) {
                false
            }
        mutex.withLock { wipe(session.serverId, sessionEnded = false, serverNotified = notified) }
        return if (notified) SignOutResult.Complete else SignOutResult.ServerNotNotified
    }

    /** A request was answered 401: the token was revoked or expired. Back to the login screen. */
    fun onUnauthorized() {
        scope.launch {
            mutex.withLock {
                val session = (_state.value as? SessionState.SignedIn)?.session ?: return@withLock
                wipe(session.serverId, sessionEnded = true)
            }
        }
    }

    private suspend fun revokeRemote(
        url: HttpUrl,
        token: String,
    ) {
        auth.credentials = AuthState.Credentials(url, token)
        try {
            apiFactory(url).logout()
        } finally {
            auth.credentials = null
        }
    }

    private fun activate(
        server: ServerEntity,
        stored: SessionEntity,
        token: String,
    ): ActiveSession {
        val baseUrl = server.url.toHttpUrl()
        auth.credentials = AuthState.Credentials(baseUrl, token)
        val role = Role.entries.firstOrNull { it.wire == stored.role } ?: Role.Unknown
        return ActiveSession(
            serverId = server.id,
            serverName = server.name,
            baseUrl = baseUrl,
            user = UserInfo(stored.userId, stored.username, role),
            deviceName = stored.deviceName,
            signedInAt = stored.signedInAt,
        )
    }

    /** Forgets the account on this device: token, session, cached library, images. Keeps the server URL. */
    private suspend fun wipe(
        serverId: Long,
        sessionEnded: Boolean,
        serverNotified: Boolean = true,
    ) {
        auth.credentials = null
        tokens.clear(serverId)
        db.sessions().deleteAll()
        db.library().wipeServer(serverId)
        onWipe()
        _state.value = SessionState.SignedOut(
            db.servers().byId(serverId)?.toRecord(),
            sessionEnded,
            !serverNotified,
            since = clock(),
        )
    }
}

internal fun ServerEntity.toRecord() = ServerRecord(id, url, name, version, allowCleartext)
