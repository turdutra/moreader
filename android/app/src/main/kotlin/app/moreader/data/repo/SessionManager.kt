package app.moreader.data.repo

import android.util.Log
import androidx.room.withTransaction
import app.moreader.data.api.ApiException
import app.moreader.data.api.LoginResponseDto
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
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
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
    /**
     * Which login of this process this is: every sign-in or restore gets the next number. A request remembers
     * the generation it was sent with, so a late 401 of an old token ([SessionManager.onUnauthorized]) cannot
     * end the session of a newer login.
     */
    val generation: Long = 0,
)

/** The invite was used and the account exists, but this device could not keep the session. */
class AccountCreatedException(
    cause: Throwable,
) : Exception("The account was created, but the session could not be stored", cause)

sealed interface SessionState {
    /** The stored session is being read at start-up. */
    data object Loading : SessionState

    /** The app's own data cannot be opened (a full phone, usually): nothing works until it can ([SessionManager.restore]). */
    data object Unavailable : SessionState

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
    /** Clears what lives outside Room (images, downloaded books, the outbox) when a session ends. */
    private val onWipe: suspend () -> Unit = {},
    /**
     * Runs at the start of [signOut], while the token still works: stop playback and send the last position
     * and listening time. It gets [BEFORE_SIGN_OUT_TIMEOUT_MS] and nothing it throws stops the sign-out.
     */
    private val beforeSignOut: suspend () -> Unit = {},
    private val clock: () -> Long = System::currentTimeMillis,
    /** Something that should not happen did, and the app went on without it: for the crash reports. */
    private val onProblem: (Throwable) -> Unit = {},
) {
    private val mutex = Mutex()
    private var generations = 0L

    /** The login whose data is being wiped, or was. */
    @Volatile
    private var ending = 0L
    private val _state = MutableStateFlow<SessionState>(SessionState.Loading)
    val state: StateFlow<SessionState> = _state

    /**
     * Whether [generation] is still signed in and not signing out. What was asked for a login can be answered after it
     * ended: such an answer must not be stored, the next user of this device would find it.
     */
    fun isCurrent(generation: Long): Boolean =
        generation != ending && (_state.value as? SessionState.SignedIn)?.session?.generation == generation

    /** Reads the stored session. Call at start-up, before any request, and again after [SessionState.Unavailable]. */
    suspend fun restore() =
        mutex.withLock {
            try {
                restoreLocked()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                onProblem(e)
                _state.value = SessionState.Unavailable
            }
        }

    private suspend fun restoreLocked() {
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
        } else if (stored != null && signOutBegan(stored.serverId)) {
            // A sign-out takes the token first and the session last: this one was cut short.
            wipe(stored.serverId, sessionEnded = false)
        } else {
            // Without a token that can be read the session stays noted: it says whose data is here ([clearOthers]).
            _state.value = SessionState.SignedOut(db.servers().lastUsed()?.toRecord(), since = clock())
        }
    }

    private suspend fun signOutBegan(serverId: Long): Boolean =
        try {
            tokens.cleared(serverId)
        } catch (_: IOException) {
            false // not known: nothing is wiped for it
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
        val response = apiFactory(url).login(username, password, deviceName.ifBlank { null })
        keep(url, info, deviceName, response)
    }

    /** Whether the invite [code] of this server can still be used (ADR 0021): 404 if not. */
    suspend fun checkInvite(
        url: HttpUrl,
        code: String,
    ) {
        apiFactory(url).checkInvite(code)
    }

    /**
     * Creates an account with an invite and signs in like [login]. If this fails after the server
     * answered (the token cannot be stored), the account exists all the same: the exception is then
     * an [AccountCreatedException].
     */
    suspend fun redeemInvite(
        url: HttpUrl,
        info: ServerInfoDto,
        code: String,
        username: String,
        password: String,
        deviceName: String,
    ) {
        val response = apiFactory(url).redeemInvite(code, username, password, deviceName.ifBlank { null })
        try {
            keep(url, info, deviceName, response)
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            throw AccountCreatedException(e)
        }
    }

    /** Stores the server, the user and the token of a new session. */
    private suspend fun keep(
        url: HttpUrl,
        info: ServerInfoDto,
        deviceName: String,
        response: LoginResponseDto,
    ) {
        try {
            mutex.withLock {
                val now = clock()
                val serverId = db.servers().save(url.toString(), info.name, info.version, !url.isHttps, now)
                clearOthers(serverId, response.user.id)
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
            withContext(NonCancellable) { runCatching { revokeRemote(url, response.token) } }
            throw e
        }
    }

    /**
     * What is stored of a server is one user's, and mostly does not say whose. A sign-out leaves nothing, but an answer
     * that was on its way can arrive after it, and a session whose token could not be read ended without one. The same
     * user finds everything as it was (also what waits to be sent), anybody else finds nothing.
     */
    private suspend fun clearOthers(
        serverId: Long,
        userId: Long,
    ) = withContext(NonCancellable) {
        val last = db.sessions().current()
        if (last != null) {
            if (last.serverId == serverId && last.userId == userId) return@withContext
            attempt { onWipe() }
            wipeRows(last.serverId)
        } else if (db.personal().syncedUsers(serverId).let { it.isNotEmpty() && it.all { user -> user == userId } }) {
            return@withContext
        }
        db.withTransaction { wipeMirrors(serverId) }
    }

    /** Runs to its end once it began: the screen that asked goes with a rotation, half a sign-out must not stay. */
    suspend fun signOut(): SignOutResult = withContext(NonCancellable) { leave() }

    private suspend fun leave(): SignOutResult {
        val session = (_state.value as? SessionState.SignedIn)?.session ?: return SignOutResult.Complete
        // The last saves need the token: they go out before it is revoked and wiped.
        // Whatever could not be sent is wiped below with the rest of the account's data.
        attempt { withTimeoutOrNull(BEFORE_SIGN_OUT_TIMEOUT_MS) { beforeSignOut() } }
        val notified =
            try {
                apiFactory(session.baseUrl).logout()
                true
            } catch (e: ApiException) {
                e.isUnauthorized // already invalid on the server: nothing left to revoke
            } catch (_: IOException) {
                false
            }
        mutex.withLock {
            // Tapped twice, or refused by the server meanwhile: it is over already.
            if (isCurrent(session.generation)) wipe(session.serverId, sessionEnded = false, serverNotified = notified)
        }
        return if (notified) SignOutResult.Complete else SignOutResult.ServerNotNotified
    }

    /**
     * A request was answered 401: the token was revoked or expired. Back to the login screen. [generation] is the
     * [ActiveSession.generation] the request was sent with: an answer to an older login's token (the user signed
     * out and in again meanwhile) says nothing about the current one and is ignored.
     */
    fun onUnauthorized(generation: Long) {
        scope.launch {
            mutex.withLock {
                val session = (_state.value as? SessionState.SignedIn)?.session ?: return@withLock
                if (session.generation != generation) return@withLock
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
            generation = ++generations,
        )
    }

    /**
     * Forgets the account on this device: token, session, cached library, images. Keeps the server URL. The token goes
     * first and the noted session last, so that a wipe the app did not live to finish is finished by [restore]; and one
     * part that fails (a full phone) does not keep the others.
     */
    private suspend fun wipe(
        serverId: Long,
        sessionEnded: Boolean,
        serverNotified: Boolean = true,
    ) = withContext(NonCancellable) {
        ending = generations
        auth.credentials = null
        attempt { tokens.clear(serverId) }
        attempt { onWipe() }
        attempt { wipeRows(serverId) }
        var server: ServerRecord? = null
        attempt { server = db.servers().byId(serverId)?.toRecord() }
        _state.value = SessionState.SignedOut(server, sessionEnded, !serverNotified, since = clock())
    }

    private suspend fun wipeRows(serverId: Long) =
        db.withTransaction {
            wipeMirrors(serverId)
            // Its download bookkeeping (the files go in `onWipe`).
            db.downloads().deleteAll()
            // What was not sent is not sent with another account's token later.
            db.outbox().deleteAll()
            db.sessions().deleteAll()
            // "Where I was" is the account's; how a phone book sounds stays with the phone.
            db.player().wipeServer(serverId)
        }

    /** What is stored of the server's, for whoever was signed in: the library, the mirrors, the Journal's answers. */
    private suspend fun wipeMirrors(serverId: Long) {
        db.library().wipeServer(serverId)
        db.personal().wipeMirrors(serverId)
        db.journal().deleteAllCache(serverId)
        db.visibility().wipeServer(serverId)
    }

    private suspend fun attempt(step: suspend () -> Unit) {
        try {
            step()
        } catch (e: CancellationException) {
            Log.w(TAG, "a step of a sign-out was cancelled", e)
        } catch (e: IOException) {
            Log.w(TAG, "a step of a sign-out failed", e)
        } catch (e: Exception) {
            onProblem(e)
        }
    }

    private companion object {
        const val TAG = "SessionManager"
    }
}

/** How long sign-out waits for the last saves before it goes on without them. */
const val BEFORE_SIGN_OUT_TIMEOUT_MS = 8_000L

internal fun ServerEntity.toRecord() = ServerRecord(id, url, name, version, allowCleartext)
