package app.moreader.identify

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.model.Role
import app.moreader.data.model.UserInfo
import app.moreader.data.repo.ActiveSession
import app.moreader.data.repo.LibraryRepository
import app.moreader.data.repo.LoadError
import app.moreader.support.FakeServer
import app.moreader.support.TestHttp
import app.moreader.ui.identify.IdentifyState
import app.moreader.ui.identify.IdentifyViewModel
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.setMain
import kotlinx.coroutines.withTimeout
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/** "Identify" over the real repository and a scripted server (ADR 0022). */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
class IdentifyViewModelTest {
    private val fake = FakeServer()
    private lateinit var db: MoreaderDatabase
    private lateinit var repo: LibraryRepository
    private val forgotten = mutableListOf<String>()

    @Before fun setUp() {
        Dispatchers.setMain(Dispatchers.Unconfined)
        db = MoreaderDatabase.inMemory(ApplicationProvider.getApplicationContext<Context>())
        fake.start()
        val session = ActiveSession(1, "Shelf", fake.baseUrl, UserInfo(8, "ana", Role.User), "Pixel")
        repo =
            LibraryRepository(
                session,
                TestHttp(listOf(fake.baseUrl)).api(fake.baseUrl),
                db,
                onUnauthorized = {},
                clock = { 1_000L },
            )
        fake.json("GET", "/api/v1/works/5", detail("dune (scan)", cover = false))
        runBlocking { repo.refreshWork(5) }
    }

    @After fun tearDown() {
        Dispatchers.resetMain()
        db.close()
        fake.stop()
    }

    private fun detail(
        title: String,
        cover: Boolean,
        matchState: String = "needs_review",
    ) = """{"id":5,"title":"$title","authors":[{"id":1,"name":"Frank Herbert","role":"author"}],"items":[],""" +
        """"locked_fields":[],"created_at":1,"updated_at":2,"can_identify":true,"match_state":"$matchState"""" +
        (if (cover) ""","cover_url":"/api/v1/works/5/cover"}""" else "}")

    private fun candidates(vararg ids: String) =
        ids.joinToString(",", "[", "]") {
            """{"provider":"openlibrary","external_id":"$it","score":0.8,"title":"Dune $it","authors":["Frank Herbert"],""" +
                """"narrators":[],"published_year":1965,""" +
                """"cover_url":"/api/v1/candidates/cover?work_id=5&provider=openlibrary&external_id=$it"}"""
        }

    private fun stored(candidates: String) =
        fake.json("GET", "/api/v1/works/5/match", """{"items":[],"candidates":$candidates,"quarantined":[]}""")

    private fun found(
        candidates: String,
        errors: String = "[]",
    ) = fake.json("GET", "/api/v1/works/5/candidates", """{"candidates":$candidates,"errors":$errors}""")

    private fun model() = IdentifyViewModel(repo, 5) { forgotten += it }

    private suspend fun IdentifyViewModel.until(check: (IdentifyState) -> Boolean) = withTimeout(10_000) { state.first(check) }

    private fun asked(path: String) = fake.requests.filter { it.url.encodedPath == path }

    @Test fun `the stored suggestions show first, with the form filled in, and nothing is searched`() =
        runBlocking {
            stored(candidates("A", "B"))
            val vm = model()
            val state = vm.until { !it.busy }
            assertEquals("dune (scan)", vm.title)
            assertEquals("Frank Herbert", vm.author)
            assertEquals("", vm.isbn)
            assertEquals(listOf("A", "B"), state.candidates!!.map { it.externalId })
            assertEquals(false, state.searched)
            assertEquals(1965, state.candidates!![0].year)
            assertEquals(
                fake.baseUrl.resolve("/api/v1/candidates/cover?work_id=5&provider=openlibrary&external_id=A").toString(),
                state.candidates!![0].coverUrl,
            )
            assertTrue(asked("/api/v1/works/5/candidates").isEmpty())
        }

    @Test fun `without suggestions it searches at once, and again with what was typed`() =
        runBlocking {
            stored("[]")
            found("[]", errors = """["googlebooks: down"]""")
            val vm = model()
            val first = vm.until { !it.busy }
            assertEquals(emptyList<Any>(), first.candidates)
            assertEquals(listOf("googlebooks: down"), first.problems)
            val auto = asked("/api/v1/works/5/candidates").single().url
            assertEquals("dune (scan)", auto.queryParameter("q"))
            assertEquals("Frank Herbert", auto.queryParameter("author"))
            assertNull(auto.queryParameter("isbn"))

            found(candidates("C"))
            vm.title = "Dune"
            vm.author = " "
            vm.isbn = "978-0-441-17271-9"
            vm.search()
            val second = vm.until { !it.busy && it.candidates!!.isNotEmpty() }
            assertEquals("C", second.candidates!!.single().externalId)
            assertTrue(second.searched)
            val typed = asked("/api/v1/works/5/candidates").last().url
            assertEquals("Dune", typed.queryParameter("q"))
            assertNull("a blank field is not sent", typed.queryParameter("author"))
            assertEquals("978-0-441-17271-9", typed.queryParameter("isbn"))
        }

    @Test fun `a confirmed candidate is applied, the book is cached anew and the old cover forgotten`() =
        runBlocking {
            stored(candidates("A"))
            fake.json("POST", "/api/v1/works/5/apply", detail("Dune", cover = true, matchState = "confirmed"))
            val vm = model()
            val candidate = vm.until { !it.busy }.candidates!!.single()

            vm.apply() // nothing was chosen: nothing is sent
            assertTrue(asked("/api/v1/works/5/apply").isEmpty())
            vm.choose(candidate)
            vm.dismiss()
            assertNull(vm.state.value.confirm)
            vm.choose(candidate)
            vm.apply()

            vm.until { it.done }
            val sent = asked("/api/v1/works/5/apply").single()
            assertEquals("""{"provider":"openlibrary","external_id":"A"}""", sent.body!!.utf8())
            val book = repo.observeWork(5).first()!!
            assertEquals("Dune", book.summary.title)
            assertEquals(false, book.needsReview)
            val cover = fake.baseUrl.resolve("/api/v1/works/5/cover").toString()
            assertEquals(listOf("$cover?size=thumb", "$cover?size=full"), forgotten)
        }

    @Test fun `none of these marks the book as having no match and reloads it`() =
        runBlocking {
            stored(candidates("A"))
            fake.on("POST", "/api/v1/works/5/no-match") { FakeServer.jsonResponse("", 204) }
            val vm = model()
            vm.until { !it.busy }
            vm.noMatch() // not asked for
            assertTrue(asked("/api/v1/works/5/no-match").isEmpty())
            fake.json("GET", "/api/v1/works/5", detail("dune (scan)", cover = false, matchState = "no_match"))
            vm.askNoMatch()
            vm.noMatch()
            vm.until { it.done }
            assertEquals(1, asked("/api/v1/works/5/no-match").size)
            assertEquals(false, repo.observeWork(5).first()!!.needsReview)
        }

    @Test fun `a refusal is kept as the server said it and the screen stays`() =
        runBlocking {
            stored(candidates("A"))
            fake.on("GET", "/api/v1/works/5/candidates") {
                FakeServer.jsonResponse("""{"error":"rate_limited","message":"x"}""", 429, "Retry-After" to "42")
            }
            fake.json("POST", "/api/v1/works/5/apply", """{"error":"candidate_gone","message":"x"}""", 404)
            val vm = model()
            val candidate = vm.until { !it.busy }.candidates!!.single()

            vm.search()
            val limited = vm.until { !it.busy && it.error != null }
            val error = limited.error as LoadError.Server
            assertEquals("rate_limited", error.code)
            assertEquals(42L, error.retryAfterSeconds)
            assertEquals("the suggestions stay", 1, limited.candidates!!.size)

            vm.choose(candidate)
            vm.apply()
            val gone = vm.until { !it.saving && (it.error as? LoadError.Server)?.code == "candidate_gone" }
            assertEquals(false, gone.done)
            assertTrue(forgotten.isEmpty())
        }

    @Test fun `without the server it says so`() =
        runBlocking {
            fake.stop()
            val vm = model()
            assertEquals(LoadError.Offline, vm.until { !it.busy }.error)
        }

    @Test fun `a comic in a series is searched by the series title, for all its volumes`() =
        runBlocking {
            val comic =
                detail("Vol. 1", cover = false).dropLast(1).replace(
                    "\"items\":[]",
                    "\"items\":[{\"id\":50,\"library_id\":1,\"kind\":\"comic\",\"files_count\":1,\"missing\":false,\"added_at\":1}]",
                ) + ",\"series\":{\"id\":4,\"name\":\"Akira\",\"index\":1.0}}"
            fake.json("GET", "/api/v1/works/5", comic)
            repo.refreshWork(5)
            stored("[]")
            found("[]")
            val vm = model()
            val state = vm.until { !it.busy }
            assertEquals("Akira", vm.title)
            assertTrue(state.comic && state.inSeries)
            assertEquals("Akira", asked("/api/v1/works/5/candidates").single().url.queryParameter("q"))
        }

    @Test fun `the credit of a description is kept with the book, and goes when the server no longer says it`() =
        runBlocking {
            val credit = ",\"source\":{\"provider\":\"anilist\",\"name\":\"AniList\",\"url\":\"https://anilist.co/manga/1\"}}"
            fake.json("GET", "/api/v1/works/5", detail("Akira", cover = false).dropLast(1) + credit)
            repo.refreshWork(5)
            assertEquals(
                "https://anilist.co/manga/1",
                repo
                    .observeWork(5)
                    .first()!!
                    .source!!
                    .url,
            )

            fake.json("GET", "/api/v1/works/5", detail("Akira", cover = false))
            repo.refreshWork(5)
            assertNull(repo.observeWork(5).first()!!.source)
        }

    @Test fun `the other volumes kept here are fetched again after a series was identified`() =
        runBlocking {
            fun volume(
                id: Int,
                title: String,
                series: Int,
            ) = detail(title, cover = false).replaceFirst("\"id\":5", "\"id\":$id").dropLast(1) +
                ",\"series\":{\"id\":$series,\"name\":\"S\",\"index\":1.0}}"

            for ((id, series) in listOf(5 to 4, 6 to 4, 7 to 9)) {
                fake.json("GET", "/api/v1/works/$id", volume(id, "old $id", series))
                repo.refreshWork(id.toLong())
            }
            for ((id, series) in listOf(6 to 4, 7 to 9)) fake.json("GET", "/api/v1/works/$id", volume(id, "new $id", series))
            repo.refreshVolumesBeside(5)
            assertEquals(
                "new 6",
                repo
                    .observeWork(6)
                    .first()!!
                    .summary.title,
            )
            assertEquals(
                "old 7",
                repo
                    .observeWork(7)
                    .first()!!
                    .summary.title,
            )
        }
}
