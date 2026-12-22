package app.moreader.library

import androidx.lifecycle.viewModelScope
import androidx.paging.testing.asSnapshot
import app.moreader.data.api.toDto
import app.moreader.data.db.ReadEntity
import app.moreader.data.library.FilterFacts
import app.moreader.data.library.FilterStatus
import app.moreader.data.library.LibraryFilter
import app.moreader.data.model.ItemKind
import app.moreader.data.phone.LocalBooks.Companion.matching
import app.moreader.data.repo.LibraryRepository
import app.moreader.support.AccountFixture
import app.moreader.support.FakeServer
import app.moreader.support.Json
import app.moreader.support.PlainTestApplication
import app.moreader.support.services
import app.moreader.ui.library.LibraryViewModel
import app.moreader.ui.library.VolatileViewStore
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.job
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.setMain
import kotlinx.coroutines.withTimeout
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** The Library's filter (ADR 0023 amendment): the same answer online and offline, and the default. */
@OptIn(ExperimentalCoroutinesApi::class)
@Config(application = PlainTestApplication::class)
@RunWith(RobolectricTestRunner::class)
class LibraryFilterTest {
    @get:Rule val folder = TemporaryFolder()
    private val fake = FakeServer()
    private val models = mutableListOf<LibraryViewModel>()
    private lateinit var a: AccountFixture

    @Before fun setUp() {
        Dispatchers.setMain(Dispatchers.Unconfined)
        fake.start()
        a = AccountFixture(fake, folder.newFolder("files"))
    }

    @After fun tearDown() {
        // Before Main is taken back: a view model still working would use it meanwhile.
        runBlocking {
            models.forEach {
                it.viewModelScope.coroutineContext.job
                    .cancelAndJoin()
            }
        }
        Dispatchers.resetMain()
        a.close()
        fake.stop()
    }

    private fun book(
        id: Int,
        kinds: String,
        genres: String,
        language: String,
        status: String? = null,
        libraries: String = "1",
    ) = Json
        .work(id.toLong(), "Book $id", kinds = kinds, libraries = libraries)
        .dropLast(1) +
        ""","genres":[$genres],"language":"$language"""" + (status?.let { ""","my_read_status":"$it"""" }.orEmpty()) + "}"

    private val books =
        arrayOf(
            book(1, "\"epub\"", "\"fantasy\"", "en"),
            book(2, "\"audio\"", "\"history\"", "pt-br", status = "finished", libraries = "2"),
            book(3, "\"epub\",\"pdf\"", "\"fantasy\",\"classics\"", "pt", status = "reading"),
            book(4, "\"comic\"", "", "ja", status = "want"),
        )

    private val cases =
        listOf(
            LibraryFilter(formats = setOf(ItemKind.Epub)) to listOf(1, 3),
            LibraryFilter(formats = setOf(ItemKind.Audio, ItemKind.Comic)) to listOf(2, 4),
            LibraryFilter(genres = setOf("classics", "history")) to listOf(2, 3),
            LibraryFilter(statuses = setOf(FilterStatus.NotStarted)) to listOf(1, 4),
            LibraryFilter(statuses = setOf(FilterStatus.Finished, FilterStatus.Reading)) to listOf(2, 3),
            LibraryFilter(libraries = setOf(2)) to listOf(2),
            LibraryFilter(languages = setOf("pt")) to listOf(2, 3),
            LibraryFilter(formats = setOf(ItemKind.Epub), genres = setOf("fantasy"), languages = setOf("en")) to listOf(1),
        )

    @Test fun `offline each filter lists what the server's rules would`() =
        runBlocking {
            fake.json("GET", "/api/v1/works", Json.page(books.size, 0, *books))
            val repo = LibraryRepository(a.session(), a.api, a.db, onUnauthorized = {})
            repo.works(null).asSnapshot() // fills the cache
            fake.stop()

            for ((filter, expected) in cases) {
                assertEquals(filter.toString(), expected.map { "Book $it" }, repo.works(null, filter).asSnapshot().map { it.title })
                assertEquals(filter.toString(), expected.map(Int::toLong).toSet(), repo.matchingWorks(filter).ids)
            }
        }

    @Test fun `a status changed on this phone counts at once, offline`() =
        runBlocking {
            fake.json("GET", "/api/v1/works", Json.page(books.size, 0, *books))
            val repo = LibraryRepository(a.session(), a.api, a.db, onUnauthorized = {})
            repo.works(null).asSnapshot()
            fake.stop()
            a.db.personal().upsertRead(ReadEntity(a.serverId, -1, 1, "finished", null, "2026-01-01", null, 1, 1, false))

            val finished = repo.matchingWorks(LibraryFilter(statuses = setOf(FilterStatus.Finished)))

            assertEquals(setOf(1L, 2L), finished.ids)
        }

    @Test fun `the server is asked in its filter language, and not at all when nothing narrows`() {
        assertNull(LibraryFilter.NONE.serverFilter())
        assertNull(LibraryFilter(showHidden = true, onPhone = true).serverFilter())
        assertEquals(
            """{"all":[{"any":[{"kind":"epub"},{"kind":"pdf"}]},{"any":[{"genre":"fantasy"}]},""" +
                """{"read_status":["unread","want"]},{"library_id":[3]},{"any":[{"language":"en"}]},{"match_state":"needs_review"}]}""",
            LibraryFilter(
                formats = setOf(ItemKind.Pdf, ItemKind.Epub),
                genres = setOf("fantasy"),
                statuses = setOf(FilterStatus.NotStarted),
                libraries = setOf(3),
                languages = setOf("en"),
                needsReview = true,
            ).serverFilter().toString(),
        )
    }

    @Test fun `the stored default speaks the server's statuses`() {
        val filter = LibraryFilter(statuses = setOf(FilterStatus.NotStarted), genres = setOf("war"), onPhone = true)

        val dto = filter.toDto()

        assertEquals(listOf("unread", "want"), dto.statuses)
        assertEquals("On this phone is not the account's", filter.copy(onPhone = false), dto.toFilter())
    }

    @Test fun `a book from the phone has a format and a status and nothing else`() {
        val facts = FilterFacts(listOf(ItemKind.Epub), onPhone = true)
        assertTrue(LibraryFilter(formats = setOf(ItemKind.Epub), onPhone = true).matches(facts))
        assertTrue(LibraryFilter(statuses = setOf(FilterStatus.NotStarted)).matches(facts))
        assertFalse(LibraryFilter(genres = setOf("war")).matches(facts))
        assertFalse(LibraryFilter(libraries = setOf(1)).matches(facts))
    }

    // ---- the default ----

    private fun settings(filter: String) =
        """{"dictionaries":[],"setup_done":true,"library_filter":$filter}"""

    private suspend fun viewModel(store: VolatileViewStore = VolatileViewStore()): LibraryViewModel {
        val services = a.services(a.phone())
        services.settings.refresh()
        return LibraryViewModel(
            LibraryRepository(a.session(), a.api, a.db, onUnauthorized = {}),
            viewStore = store,
            local = services.localBooks,
            filters = services.filters,
        ).also { models += it }
    }

    private fun AccountFixture.phone() =
        app.moreader.data.phone.PhoneBooks(
            filesDir,
            db,
            app.moreader.data.phone
                .Media3AudioTags(context),
            pdfCover = { null },
        )

    private suspend fun LibraryViewModel.awaitFilter(condition: (LibraryFilter) -> Boolean) =
        withTimeout(5_000) { filter.first(condition) }

    @Test fun `the default another device made is applied at start, and Back to default returns to it`() =
        runBlocking {
            fake.json("GET", "/api/v1/me/settings", settings("""{"genres":["fantasy"],"formats":["epub"]}"""))
            val library = viewModel()
            val default = LibraryFilter(formats = setOf(ItemKind.Epub), genres = setOf("fantasy"))

            assertEquals(default, library.awaitFilter { it.narrows })
            assertFalse(library.changed.value)

            library.applyFilter(LibraryFilter(formats = setOf(ItemKind.Pdf)))
            library.awaitFilter { it.formats == setOf(ItemKind.Pdf) }
            assertTrue(library.changed.value)

            library.clearFilter()
            library.awaitFilter { it.count == 0 }
            assertTrue("cleared differs from the default: the line offers the way back", library.changed.value)

            library.backToDefault()
            assertEquals(default, library.awaitFilter { it.narrows })
            assertFalse(library.changed.value)
        }

    @Test fun `Make default is kept offline and sent to the account without On this phone`() =
        runBlocking {
            fake.json("GET", "/api/v1/me/settings", settings("null"))
            val store = VolatileViewStore()
            val library = viewModel(store)

            library.makeDefault(LibraryFilter(genres = setOf("war"), onPhone = true))

            assertTrue(store.onPhoneByDefault(""))
            withTimeout(5_000) {
                while (a.db
                        .outbox()
                        .all(a.serverId, a.userId)
                        .isEmpty()
                ) {
                    kotlinx.coroutines.delay(10)
                }
            }
            val sent = a.db
                .outbox()
                .all(a.serverId, a.userId)
                .single()
                .payloadJson
            assertTrue(sent, sent.contains("\"genres\":[\"war\"]"))
            assertFalse(sent, sent.contains("phone"))
            assertFalse(library.changed.value)
            assertEquals(LibraryFilter(genres = setOf("war"), onPhone = true), library.filter.value)
        }

    @Test fun `showing what is on the phone leaves the default alone`() =
        runBlocking {
            fake.json("GET", "/api/v1/me/settings", settings("null"))
            val store = VolatileViewStore()
            val library = viewModel(store)

            library.showOnPhone()

            library.awaitFilter { it.onPhone }
            assertTrue(library.changed.value)
            assertFalse(store.onPhoneByDefault(""))
        }

    @Test fun `the phone's own books go through the same filter`() {
        val facts = FilterFacts(listOf(ItemKind.Audio), onPhone = true)
        val summary =
            app.moreader.data.model.WorkSummary(
                -1,
                "Own",
                null,
                emptyList(),
                null,
                listOf(ItemKind.Audio),
                false,
                null,
                null,
                null,
                facts = facts,
            )
        assertEquals(1, listOf(summary).matching("", LibraryFilter(formats = setOf(ItemKind.Audio))).size)
        assertEquals(0, listOf(summary).matching("", LibraryFilter(languages = setOf("en"))).size)
    }
}
