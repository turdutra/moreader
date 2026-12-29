package app.moreader.repo

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import app.moreader.data.api.ApiException
import app.moreader.data.api.MoreaderApi
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.net.AuthState
import app.moreader.data.net.CleartextPolicy
import app.moreader.data.net.HttpClientFactory
import app.moreader.data.repo.SessionManager
import app.moreader.data.repo.SessionState
import app.moreader.data.repo.SignOutResult
import app.moreader.support.FakeServer
import app.moreader.support.InMemoryTokenStore
import app.moreader.support.Json
import app.moreader.support.expectThrows
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import mockwebserver3.MockResponse
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class SessionManagerTest {
    private val fake = FakeServer()
    private val tokens = InMemoryTokenStore()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private lateinit var db: MoreaderDatabase
    private var wiped = 0
    private val order = mutableListOf<String>()
    private var tokenDuringHook: String? = null
    private var beforeSignOut: suspend () -> Unit = {}
    private var generationClock = 5_000L

    /** A manager with its own HTTP stack, as after an app restart. */
    private fun manager(): Triple<SessionManager, AuthState, CleartextPolicy> {
        val policy = CleartextPolicy()
        val auth = AuthState()
        val client = HttpClientFactory.create(policy, auth, "test")
        return Triple(
            SessionManager(
                db,
                tokens,
                auth,
                policy,
                { MoreaderApi(it, client) },
                scope,
                onWipe = {
                    wiped++
                    order += "wipe"
                },
                beforeSignOut = {
                    tokenDuringHook = auth.credentials?.token
                    order += "before"
                    beforeSignOut()
                },
                clock = { 5_000L },
            ),
            auth,
            policy,
        )
    }

    @Before fun setUp() {
        db = MoreaderDatabase.inMemory(ApplicationProvider.getApplicationContext<Context>())
        fake.json("GET", "/api/v1/info", Json.SERVER_INFO)
        fake.json("POST", "/api/v1/auth/login", Json.LOGIN)
        fake.on("POST", "/api/v1/auth/logout") { MockResponse.Builder().code(204).build() }
        fake.start()
    }

    @After fun tearDown() {
        scope.cancel()
        db.close()
        fake.stop()
    }

    private suspend fun signIn(sessions: SessionManager) {
        sessions.restore()
        val info = sessions.checkServer(fake.baseUrl, cleartextConfirmed = true)
        sessions.login(fake.baseUrl, info, "arthur", "pw", "Pixel 8")
    }

    private suspend fun awaitSignedOut(sessions: SessionManager) =
        withContext(Dispatchers.Default) {
            withTimeout(5_000) { sessions.state.first { it is SessionState.SignedOut } as SessionState.SignedOut }
        }

    @Test fun `starts loading, then signed out when nothing is stored`() =
        runTest {
            val (sessions) = manager()
            assertEquals(SessionState.Loading, sessions.state.value)
            sessions.restore()
            assertEquals(SessionState.SignedOut(null, since = 5_000L), sessions.state.value)
        }

    @Test fun `plain http needs the user's confirmation`() =
        runTest {
            val (sessions) = manager()
            sessions.restore()
            assertFalse(sessions.isCleartextConfirmed(fake.baseUrl))
            expectThrows<IllegalArgumentException> { sessions.checkServer(fake.baseUrl, cleartextConfirmed = false) }
            assertEquals("Test shelf", sessions.checkServer(fake.baseUrl, cleartextConfirmed = true).name)
            assertTrue(sessions.isCleartextConfirmed(fake.baseUrl))
        }

    @Test fun `login stores the server, the user and the token, and the client uses the token`() =
        runTest {
            val (sessions, auth) = manager()
            signIn(sessions)

            val state = sessions.state.value as SessionState.SignedIn
            assertEquals("arthur", state.session.user.username)
            assertEquals("Test shelf", state.session.serverName)
            assertEquals(mapOf(state.session.serverId to "tok-123"), tokens.tokens)
            assertEquals("tok-123", auth.credentials?.token)
            val server = db.servers().byId(state.session.serverId)!!
            assertTrue("http server remembered as confirmed", server.allowCleartext)
            assertEquals("Pixel 8", db.sessions().current()!!.deviceName)
            // The password is never stored anywhere in Room.
            assertEquals(
                """{"username":"arthur","password":"pw","device_name":"Pixel 8"}""",
                fake.requests
                    .last()
                    .body
                    ?.utf8(),
            )
        }

    @Test fun `a wrong password stores nothing`() =
        runTest {
            fake.on("POST", "/api/v1/auth/login") {
                FakeServer.jsonResponse("""{"error":"invalid_credentials","message":"nope"}""", 401)
            }
            val (sessions) = manager()
            sessions.restore()
            val info = sessions.checkServer(fake.baseUrl, true)
            val e = expectThrows<ApiException> { sessions.login(fake.baseUrl, info, "arthur", "bad", "Pixel") }
            assertEquals("invalid_credentials", e.code)
            assertTrue(tokens.tokens.isEmpty())
            assertNull(db.sessions().current())
            assertTrue(sessions.state.value is SessionState.SignedOut)
        }

    @Test fun `the session survives a restart and the confirmed cleartext host with it`() =
        runTest {
            signIn(manager().first)

            val (restarted, auth, policy) = manager()
            assertFalse("fail closed until restore has read the confirmed hosts", policy.isAllowed(fake.baseUrl))
            restarted.restore()
            assertTrue(policy.isAllowed(fake.baseUrl))
            assertEquals("arthur", (restarted.state.value as SessionState.SignedIn).session.user.username)
            assertEquals("tok-123", auth.credentials?.token)
        }

    @Test fun `a session whose token is gone falls back to signed out, with nothing lost`() =
        runTest {
            signIn(manager().first)
            synced(1, 7, "mine")
            tokens.tokens.clear() // e.g. its file was damaged

            val (restarted) = manager()
            restarted.restore()
            val state = restarted.state.value as SessionState.SignedOut
            assertEquals(fake.baseUrl.toString(), state.lastServer?.url)
            assertEquals("nobody signed out", 0, wiped)
            login(restarted, "arthur")
            assertEquals("mine", db.personal().review(1, 3)!!.body)
            assertEquals("what waited to be sent still waits", 1, db.outbox().countAll())
        }

    @Test fun `sign out revokes the token on the server and wipes the device`() =
        runTest {
            val (sessions, auth) = manager()
            signIn(sessions)
            val serverId = (sessions.state.value as SessionState.SignedIn).session.serverId
            db.library().upsertWorks(listOf(cachedWork(serverId)))

            assertEquals(SignOutResult.Complete, sessions.signOut())

            val logout = fake.requests.last()
            assertEquals("/api/v1/auth/logout", logout.url.encodedPath)
            assertEquals("Bearer tok-123", logout.headers["Authorization"])
            assertTrue(tokens.tokens.isEmpty())
            assertNull(auth.credentials)
            assertNull(db.sessions().current())
            assertTrue("cached library wiped", db.library().rawWorks(androidx.sqlite.db.SimpleSQLiteQuery("SELECT * FROM works")).isEmpty())
            assertEquals(1, wiped)
            val out = sessions.state.value as SessionState.SignedOut
            assertEquals("the server URL is kept for the next login", fake.baseUrl.toString(), out.lastServer?.url)
            assertFalse(out.sessionEnded)
            assertFalse(out.serverNotNotified)
        }

    @Test fun `sign out drops the journal's drafts and clippings of the account, and keeps the phone's`() =
        runTest {
            val (sessions, _) = manager()
            signIn(sessions)
            val serverId = (sessions.state.value as SessionState.SignedIn).session.serverId

            fun clipping(
                owner: Long,
                id: String,
            ) = app.moreader.data.db.ClippingEntity(
                serverId = owner,
                id = id,
                workId = 1,
                itemId = 5,
                itemKind = "epub",
                kind = "quote",
                quote = "words",
                note = null,
                locatorJson = null,
                pageIndex = null,
                rectX = null,
                rectY = null,
                rectW = null,
                rectH = null,
                positionS = null,
                spanS = null,
                sourceHighlightId = null,
                createdAt = 1,
                updatedAt = 1,
                deleted = false,
            )
            db.journal().upsertClipping(clipping(serverId, "mine"))
            db.journal().upsertClipping(clipping(0, "on-the-phone"))
            db.journal().upsertCache(
                app.moreader.data.db
                    .JournalCacheEntity(serverId, "draft:review:3", "{}", 1),
            )
            db.journal().upsertCache(
                app.moreader.data.db
                    .JournalCacheEntity(serverId, "summary:2026", "{}", 1),
            )

            sessions.signOut()

            assertNull(db.journal().clipping(serverId, "mine"))
            assertNull(db.journal().cache(serverId, "draft:review:3"))
            assertNull(db.journal().cache(serverId, "summary:2026"))
            // A book from the phone belongs to the phone, with its notes.
            assertEquals("words", db.journal().clipping(0, "on-the-phone")!!.quote)
        }

    @Test fun `sign out while offline still wipes everything and says the server was not told`() =
        runTest {
            val (sessions) = manager()
            signIn(sessions)
            fake.stop()

            assertEquals(SignOutResult.ServerNotNotified, sessions.signOut())
            assertTrue(tokens.tokens.isEmpty())
            assertNull(db.sessions().current())
            assertTrue((sessions.state.value as SessionState.SignedOut).serverNotNotified)
        }

    @Test fun `a revoked token ends the session`() =
        runTest {
            val (sessions, auth) = manager()
            signIn(sessions)

            sessions.onUnauthorized((sessions.state.value as SessionState.SignedIn).session.generation)
            val out = awaitSignedOut(sessions)

            assertTrue(out.sessionEnded)
            assertTrue(tokens.tokens.isEmpty())
            assertNull(auth.credentials)
        }

    @Test fun `a late 401 of an old login does not end the new session`() =
        runTest {
            val (sessions, auth) = manager()
            signIn(sessions)
            val old = (sessions.state.value as SessionState.SignedIn).session
            sessions.signOut()
            val info = sessions.checkServer(fake.baseUrl, true)
            sessions.login(fake.baseUrl, info, "arthur", "pw", "Pixel 8")
            val current = (sessions.state.value as SessionState.SignedIn).session
            assertTrue("a new login has a new generation", current.generation != old.generation)

            sessions.onUnauthorized(old.generation) // the old token's request answered late
            withContext(Dispatchers.Default) { kotlinx.coroutines.delay(300) }
            assertTrue("still signed in", sessions.state.value is SessionState.SignedIn)
            assertEquals("tok-123", auth.credentials?.token)

            sessions.onUnauthorized(current.generation) // the current token really was refused
            assertTrue(awaitSignedOut(sessions).sessionEnded)
        }

    @Test fun `sign out sends the last saves while the token still works, then wipes`() =
        runTest {
            val (sessions, auth) = manager()
            signIn(sessions)
            beforeSignOut = { order += "saves-sent-with-${auth.credentials?.token}" }

            sessions.signOut()

            assertEquals("tok-123", tokenDuringHook)
            assertEquals(listOf("before", "saves-sent-with-tok-123", "wipe"), order)
            assertNull(auth.credentials)
        }

    @Test fun `a hook that fails or hangs does not keep the user signed in`() =
        runTest {
            val (sessions) = manager()
            signIn(sessions)
            beforeSignOut = { throw java.io.IOException("offline") }
            assertEquals(SignOutResult.Complete, sessions.signOut())
            assertTrue(sessions.state.value is SessionState.SignedOut)
        }

    @Test fun `sign out empties the outbox, so nothing goes out with the next account's token`() =
        runTest {
            val (sessions) = manager()
            signIn(sessions)
            val serverId = (sessions.state.value as SessionState.SignedIn).session.serverId
            db.outbox().insert(
                app.moreader.data.db
                    .OutboxEntity(serverId = serverId, userId = 1, kind = "listening", payloadJson = "{}", createdAt = 1),
            )

            sessions.signOut()

            assertEquals(0, db.outbox().countAll())
        }

    @Test fun `sign out also wipes the offline mirrors, the sync cursors and the download bookkeeping`() =
        runTest {
            val (sessions) = manager()
            signIn(sessions)
            val serverId = (sessions.state.value as SessionState.SignedIn).session.serverId
            val personal = db.personal()
            personal.upsertProgress(
                app.moreader.data.db
                    .ProgressEntity(serverId, 5, "{}", 10.0, null, 1, 1, null),
            )
            personal.upsertHidden(
                app.moreader.data.db
                    .HiddenWorkEntity(serverId, 6, 1, 1, false),
            )
            personal.upsertAnnotation(
                app.moreader.data.db
                    .AnnotationEntity(serverId, "u", 7, "bookmark", "{}", 3, null, null, 1, 1, false),
            )
            personal.upsertSyncState(
                app.moreader.data.db
                    .SyncStateEntity(serverId, 1, 100, 100, 1),
            )
            db.downloads().upsert(
                app.moreader.data.db
                    .DownloadEntity(serverId, 1, 5, 5, "epub", "Dune", null, null, "complete", 1, 1, 0, null, 1, 1),
            )

            sessions.signOut()

            assertNull(personal.progress(serverId, 5))
            assertEquals(emptyList<Long>(), personal.hiddenIds(serverId))
            assertNull(personal.annotation(serverId, "u"))
            assertNull(personal.syncState(serverId, 1))
            assertEquals(0, db.downloads().all(serverId, 1).size)
        }

    @Test fun `if the token cannot be stored the new server session is revoked again`() =
        runTest {
            val (sessions, auth) = manager()
            sessions.restore()
            val info = sessions.checkServer(fake.baseUrl, true)
            tokens.failOnSave = true
            expectThrows<java.security.GeneralSecurityException> { sessions.login(fake.baseUrl, info, "arthur", "pw", "Pixel") }
            val logout = fake.requests.last()
            assertEquals("/api/v1/auth/logout", logout.url.encodedPath)
            assertEquals("Bearer tok-123", logout.headers["Authorization"])
            assertNull("the temporary token is not kept", auth.credentials)
            assertTrue(sessions.state.value is SessionState.SignedOut)
        }

    private fun cachedWork(serverId: Long) =
        app.moreader.data.db.WorkEntity(
            serverId,
            1,
            "T",
            null,
            "[]",
            null,
            ",epub,",
            false,
            null,
            null,
            null,
            null,
            null,
            "t",
            "t",
            0,
        )

    @Test fun `signing out keeps the books from the phone and what was read in them`() =
        runTest {
            val (sessions, _, _) = manager()
            signIn(sessions)
            val id = db.phone().insert(
                app.moreader.data.db
                    .PhoneBookEntity(0, "epub", "Dune", "", 10, "v2:1-a", 1),
            )
            db.personal().upsertProgress(
                app.moreader.data.db
                    .ProgressEntity(0, -id, "{}", 40.0, null, 10, 0, null),
            )

            sessions.signOut()

            assertEquals("Dune", db.phone().get(id)!!.title)
            assertEquals(40.0, db.personal().progress(0, -id)!!.percent, 0.0)
        }

    // ---- a session that ends in an unusual way ----

    /** What the last sync left on the device: a review, and whose it is. */
    private suspend fun synced(
        serverId: Long,
        userId: Long,
        text: String,
    ) {
        db.personal().upsertReview(
            app.moreader.data.db
                .ReviewEntity(serverId, 3, 8, text, true, 1, 1, false),
        )
        db.personal().upsertSyncState(
            app.moreader.data.db
                .SyncStateEntity(serverId, userId, 5, 5, 5),
        )
        db.outbox().insert(
            app.moreader.data.db
                .OutboxEntity(serverId = serverId, userId = userId, kind = "review_put", payloadJson = "{}", createdAt = 1),
        )
    }

    private fun loginAs(
        id: Long,
        name: String,
    ) = fake.json("POST", "/api/v1/auth/login", """{"token":"tok-$name","user":{"id":$id,"username":"$name","role":"user"}}""")

    private suspend fun login(
        sessions: SessionManager,
        name: String,
    ) = sessions.login(fake.baseUrl, sessions.checkServer(fake.baseUrl, true), name, "pw", "Pixel 8")

    @Test fun `a sign-out the app did not live to finish is finished at the next start`() =
        runTest {
            val (sessions) = manager()
            signIn(sessions)
            val serverId = (sessions.state.value as SessionState.SignedIn).session.serverId
            synced(serverId, 7, "mine")
            // Killed after the token went: files and rows are still there.
            tokens.clear(serverId)

            val (restarted) = manager()
            restarted.restore()

            assertTrue(restarted.state.value is SessionState.SignedOut)
            assertEquals("the files went too", 1, wiped)
            assertNull(db.personal().review(serverId, 3))
            assertEquals(0, db.outbox().countAll())
        }

    @Test fun `a step of the sign-out that fails does not keep the others, nor the user signed in`() =
        runTest {
            val (_, auth, policy) = manager()
            val client = HttpClientFactory.create(policy, auth, "test")
            val problems = mutableListOf<Throwable>()
            val sessions =
                SessionManager(
                    db,
                    tokens,
                    auth,
                    policy,
                    { MoreaderApi(it, client) },
                    scope,
                    onWipe = { error("the images cannot be deleted") },
                    onProblem = { problems += it },
                )
            signIn(sessions)
            val serverId = (sessions.state.value as SessionState.SignedIn).session.serverId
            synced(serverId, 7, "mine")

            sessions.signOut()

            assertTrue(sessions.state.value is SessionState.SignedOut)
            assertNull(db.personal().review(serverId, 3))
            assertEquals("the images cannot be deleted", problems.single().message)
        }

    @Test fun `a sign-out whose screen goes away is still a whole sign-out`() =
        runTest {
            val (sessions) = manager()
            signIn(sessions)
            val asked = kotlinx.coroutines.CompletableDeferred<Unit>()
            val go = kotlinx.coroutines.CompletableDeferred<Unit>()
            beforeSignOut = {
                asked.complete(Unit)
                go.await()
            }
            val screen = scope.launch { sessions.signOut() }
            asked.await()
            screen.cancel() // a rotation
            go.complete(Unit)
            screen.join()

            assertTrue(sessions.state.value is SessionState.SignedOut)
            assertTrue(tokens.tokens.isEmpty())
            assertEquals(1, wiped)
        }

    @Test fun `a token that cannot be read signs out but loses nothing, and the same user goes on`() =
        runTest {
            signIn(manager().first)
            synced(1, 7, "mine")
            tokens.unreadable = true

            val (restarted) = manager()
            restarted.restore()
            assertTrue(restarted.state.value is SessionState.SignedOut)
            assertEquals(0, wiped)

            // The next start may read it again.
            tokens.unreadable = false
            val (again) = manager()
            again.restore()
            assertTrue(again.state.value is SessionState.SignedIn)

            tokens.unreadable = true
            val (last) = manager()
            last.restore()
            tokens.unreadable = false
            login(last, "arthur")
            assertEquals("mine", db.personal().review(1, 3)!!.body)
            assertEquals("what waited to be sent still waits", 1, db.outbox().countAll())
        }

    @Test fun `another user never finds what the last one left`() =
        runTest {
            signIn(manager().first)
            synced(1, 7, "mine")
            tokens.unreadable = true
            val (restarted) = manager()
            restarted.restore()
            tokens.unreadable = false
            loginAs(8, "ana")

            login(restarted, "ana")

            assertNull(db.personal().review(1, 3))
            assertEquals(0, db.outbox().countAll())
            assertEquals("ana", db.sessions().current()!!.username)

            // Nor what an answer brought that came after the sign-out.
            restarted.signOut()
            synced(1, 8, "ana's")
            loginAs(7, "arthur")
            login(restarted, "arthur")
            assertNull(db.personal().review(1, 3))
        }

    @Test fun `a login that is ending is not current any more`() =
        runTest {
            val (sessions) = manager()
            signIn(sessions)
            val generation = (sessions.state.value as SessionState.SignedIn).session.generation
            assertTrue(sessions.isCurrent(generation))
            sessions.signOut()
            assertFalse(sessions.isCurrent(generation))
            login(sessions, "arthur")
            assertFalse(sessions.isCurrent(generation))
            assertTrue(sessions.isCurrent((sessions.state.value as SessionState.SignedIn).session.generation))
        }

    @Test fun `data that cannot be opened is said, and tried again when asked`() =
        runTest {
            val problems = mutableListOf<Throwable>()
            val auth = AuthState()
            val policy = CleartextPolicy()
            val client = HttpClientFactory.create(policy, auth, "test")
            val sessions = SessionManager(db, tokens, auth, policy, { MoreaderApi(it, client) }, scope, onProblem = { problems += it })
            val sql = db.openHelper.writableDatabase
            sql.execSQL("ALTER TABLE servers RENAME TO away")

            sessions.restore()
            assertEquals(SessionState.Unavailable, sessions.state.value)
            assertEquals(1, problems.size)

            sql.execSQL("ALTER TABLE away RENAME TO servers")
            sessions.restore()
            assertTrue(sessions.state.value is SessionState.SignedOut)
        }
}
