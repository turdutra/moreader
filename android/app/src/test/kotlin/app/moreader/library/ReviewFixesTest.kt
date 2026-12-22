package app.moreader.library

import android.content.Context
import androidx.paging.PagingSource
import androidx.test.core.app.ApplicationProvider
import app.moreader.data.api.ApiJson
import app.moreader.data.db.ProgressEntity
import app.moreader.data.library.FilterStatus
import app.moreader.data.library.LibraryFilter
import app.moreader.data.model.WorkSummary
import app.moreader.data.phone.LocalBooks.Companion.matching
import app.moreader.data.phone.Media3AudioTags
import app.moreader.data.phone.PhoneBooks
import app.moreader.data.phone.PhoneIds
import app.moreader.data.repo.LibraryRepository
import app.moreader.data.repo.Mappers
import app.moreader.data.repo.WorkQueries
import app.moreader.data.repo.WorksPagingSource
import app.moreader.support.AccountFixture
import app.moreader.support.FakeServer
import app.moreader.support.Json
import app.moreader.support.PhoneFixtures
import app.moreader.support.PlainTestApplication
import app.moreader.support.services
import app.moreader.ui.library.PreferencesViewStore
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** What the review of the v0.1.8 app found. */
@Config(application = PlainTestApplication::class)
@RunWith(RobolectricTestRunner::class)
class ReviewFixesTest {
    @get:Rule val folder = TemporaryFolder()
    private val fake = FakeServer()
    private lateinit var a: AccountFixture
    private val context: Context = ApplicationProvider.getApplicationContext()

    @Before fun setUp() {
        fake.start()
        a = AccountFixture(fake, folder.newFolder("files"))
    }

    @After fun tearDown() {
        a.close()
        fake.stop()
    }

    private fun works(vararg ids: Int) = ids.map { Json.work(it.toLong(), "Book $it") }.toTypedArray()

    private fun source(order: () -> List<Long>) =
        WorksPagingSource(
            a.api,
            a.db.library(),
            Mappers(a.serverId, a.api, ApiJson),
            a.serverId,
            null,
            LibraryFilter.NONE,
            {
                val rows = a.db
                    .library()
                    .rawWorks(WorkQueries.all(a.serverId, null))
                    .associateBy { it.id }
                order().mapNotNull(rows::get)
            },
            {},
            {},
            { 0L },
        )

    private suspend fun WorksPagingSource.page(key: Int?): PagingSource.LoadResult.Page<Int, WorkSummary> {
        val params =
            if (key == null) {
                PagingSource.LoadParams.Refresh<Int>(null, 2, false)
            } else {
                PagingSource.LoadParams.Append(key, 2, false)
            }
        return load(params) as PagingSource.LoadResult.Page
    }

    @Test fun `a list reordered between two pages gives no book twice, online`() =
        runBlocking {
            fake.on("GET", "/api/v1/works") { request ->
                if (request.url.queryParameter("offset") == "0") {
                    FakeServer.jsonResponse(Json.page(4, 0, *works(1, 2)))
                } else {
                    // Book 2 moved down meanwhile.
                    FakeServer.jsonResponse(Json.page(4, 2, *works(2, 3)))
                }
            }
            val source = source { emptyList() }

            val first = source.page(null)
            val second = source.page(first.nextKey)

            assertEquals(listOf(1L, 2L, 3L), (first.data + second.data).map { it.id })
        }

    @Test fun `a list reordered between two pages gives no book twice, offline`() =
        runBlocking {
            fake.json("GET", "/api/v1/works", Json.page(4, 0, *works(1, 2, 3, 4)))
            LibraryRepository(a.session(), a.api, a.db, onUnauthorized = {}).checkStoredBooks()
            fake.stop()
            var order = listOf(1L, 2L, 3L, 4L)
            val source = source { order }

            val first = source.page(null)
            order = listOf(3L, 1L, 2L, 4L)
            val second = source.page(first.nextKey)

            val ids = (first.data + second.data).map { it.id }
            assertEquals(ids.distinct(), ids)
            // What follows the last book shown.
            assertEquals(listOf(1L, 2L, 4L), ids)
        }

    @Test fun `On this phone by default belongs to the account that chose it`() {
        context
            .getSharedPreferences("library", Context.MODE_PRIVATE)
            .edit()
            .putBoolean("on_phone_by_default", true)
            .commit()
        val store = PreferencesViewStore(context)

        assertTrue("the value kept before goes to who is signed in", store.onPhoneByDefault("1:7"))
        assertFalse("another user starts without it", store.onPhoneByDefault("1:8"))
        store.setOnPhoneByDefault("1:8", true)
        store.setOnPhoneByDefault("1:7", false)
        assertTrue(store.onPhoneByDefault("1:8"))
        assertFalse(store.onPhoneByDefault("1:7"))
    }

    @Test fun `a phone book with a saved position is being read`() =
        runBlocking {
            val phone = PhoneBooks(a.filesDir, a.db, Media3AudioTags(context), pdfCover = { null })
            val added = phone.import(listOf(PhoneFixtures.source("book.epub")), 0, 0, false).added.single()
            val local = a.services(phone).localBooks!!
            val reading = LibraryFilter(statuses = setOf(FilterStatus.Reading))
            assertTrue(
                local
                    .phoneBooks()
                    .first()
                    .matching("", reading)
                    .isEmpty(),
            )

            val item = PhoneIds.itemId(added.id)
            a.db.personal().upsertProgress(ProgressEntity(PhoneIds.SERVER_ID, item, "{}", 30.0, null, 5, 0, null))

            assertEquals(
                listOf(item),
                local
                    .phoneBooks()
                    .first()
                    .matching("", reading)
                    .map { it.id },
            )
            val notStarted = LibraryFilter(statuses = setOf(FilterStatus.NotStarted))
            assertTrue(
                local
                    .phoneBooks()
                    .first()
                    .matching("", notStarted)
                    .isEmpty(),
            )
        }

    @Test fun `books kept without genres are counted until the server was asked about them`() =
        runBlocking {
            // An older answer: no genres at all.
            fake.json("GET", "/api/v1/works", Json.page(1, 0, *works(1)))
            val repo = LibraryRepository(a.session(), a.api, a.db, onUnauthorized = {})
            repo.checkStoredBooks()
            a.db.library().upsertWorks(
                listOf(
                    a.db
                        .library()
                        .work(a.serverId, 1)!!
                        .copy(id = 2, genres = null),
                ),
            )
            assertEquals(1, repo.observeUnchecked().first())

            assertTrue(repo.checkStoredBooks())

            assertEquals(0, repo.observeUnchecked().first())
        }
}
