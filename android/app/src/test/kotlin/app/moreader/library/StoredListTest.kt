package app.moreader.library

import androidx.paging.testing.asSnapshot
import app.moreader.data.api.ApiJson
import app.moreader.data.db.CollectionEntity
import app.moreader.data.db.CollectionWorkEntity
import app.moreader.data.db.ItemEntity
import app.moreader.data.db.ProgressEntity
import app.moreader.data.db.ReviewEntity
import app.moreader.data.db.WorkEntity
import app.moreader.data.library.LibraryFilter
import app.moreader.data.library.LibrarySort
import app.moreader.data.library.SortKey
import app.moreader.data.model.ItemKind
import app.moreader.data.model.Role
import app.moreader.data.model.UserInfo
import app.moreader.data.outbox.Outbox
import app.moreader.data.repo.ActiveSession
import app.moreader.data.repo.LibraryRepository
import app.moreader.data.repo.Mappers
import app.moreader.data.sync.FolderRepository
import app.moreader.data.sync.SyncWriter
import app.moreader.support.CountedDatabase
import app.moreader.support.FakeServer
import app.moreader.support.PlainTestApplication
import app.moreader.support.TestHttp
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** What a large stored library costs to show and to scroll, and that it is still the same list. */
@Config(application = PlainTestApplication::class)
@RunWith(RobolectricTestRunner::class)
class StoredListTest {
    private val fake = FakeServer()
    private val counted = CountedDatabase()
    private val db = counted.db
    private lateinit var repo: LibraryRepository

    @Before fun setUp() {
        fake.start()
        val http = TestHttp(listOf(fake.baseUrl))
        repo =
            LibraryRepository(
                ActiveSession(1, "Shelf", fake.baseUrl, UserInfo(7, "arthur", Role.Admin), "Pixel"),
                http.api(fake.baseUrl),
                db,
                onUnauthorized = {},
            )
    }

    @After fun tearDown() {
        db.close()
        fake.stop()
    }

    private fun work(
        id: Long,
        title: String = "Book %05d".format(id),
        author: String = "Writer $id",
        cachedAt: Long = 0,
        kinds: String = ",epub,",
        series: Long? = null,
    ) = WorkEntity(
        serverId = 1,
        id = id,
        title = title,
        subtitle = null,
        contributorsJson = """[{"id":$id,"name":"$author","role":"author"}]""",
        coverPath = null,
        kinds = kinds,
        missing = false,
        ratingHalfStars = null,
        readStatus = null,
        seriesId = series,
        seriesName = series?.let { "Series $it" },
        seriesIndex = null,
        sortTitle = Mappers.sortKey(title),
        searchText = Mappers.searchText(title, null, listOf(author)),
        cachedAt = cachedAt,
    )

    @Test fun `scrolling the stored list puts it in order once and reads the rows as they are reached`() =
        runBlocking {
            db.library().putWorks((1L..2_000L).map { work(it) })
            fake.stop()

            var shown = 0
            val queries = counted.during("works") { shown = repo.works(null).asSnapshot { scrollTo(420) }.size }

            assertTrue("$shown", shown > 420)
            assertEquals("the whole list", 1, queries.count { "AS contributorsJson FROM works" in it })
            assertEquals("no other look at every row", 0, queries.count { it.startsWith("SELECT * FROM works") && "AND id IN (?" !in it })
        }

    @Test fun `the stored order is the one of the books themselves`() =
        runBlocking {
            db.library().putWorks(
                listOf(
                    work(1, "Émile", "Zola, Émile"),
                    work(2, "dune", "Frank Herbert", series = 5),
                    work(3, "Emma", "Jane Austen", kinds = ",epub,audio,"),
                    work(4, "'Tis", "Frank McCourt"),
                ),
            )
            db.personal().upsertReview(ReviewEntity(1, 3, 9, "", true, 1, 1, deleted = false))
            db.library().upsertItems(
                listOf(
                    ItemEntity(1, 40, 4, 1, "epub", 1, false, 1, null, null),
                ),
            )
            db.personal().upsertProgress(ProgressEntity(1, 40, "{}", 10.0, null, updatedAt = 500, changedAt = 0, deviceId = null))
            fake.stop()

            suspend fun titles(
                sort: LibrarySort,
                filter: LibraryFilter = LibraryFilter.NONE,
            ) = repo.works(null, filter, sort = sort).asSnapshot().map { it.id }

            assertEquals(listOf(2L, 1L, 3L, 4L), titles(LibrarySort.DEFAULT))
            assertEquals("by surname, from the names", listOf(3L, 2L, 4L, 1L), titles(LibrarySort(SortKey.Author)))
            assertEquals("rated here first", 3L, titles(LibrarySort(SortKey.Rating)).first())
            assertEquals("read here first", 4L, titles(LibrarySort(SortKey.LastRead)).first())
            assertEquals(listOf(3L), titles(LibrarySort.DEFAULT, LibraryFilter(formats = setOf(ItemKind.Audio))))
            assertEquals(listOf(2L, 1L, 3L, 4L), repo.cachedIds(null, LibraryFilter.NONE))
            // What the phone knows better than the last answer is on the card too.
            assertEquals(
                9,
                repo
                    .works("emma")
                    .asSnapshot()
                    .single()
                    .ratingHalfStars,
            )
        }

    @Test fun `books that come back from the server as they were are not written`() =
        runBlocking {
            val books = (1L..200L).map { work(it) }
            db.library().upsertWorks(books)

            val again = counted.during("works") { db.library().upsertWorks(books.map { it.copy(cachedAt = 99) }) }
            assertEquals("one question for the page and no write", listOf("SELECT"), again.map { it.trim().substringBefore(' ') })

            val changed = counted.during("works") {
                db.library().upsertWorks(
                    books.map {
                        if (it.id ==
                            7L
                        ) {
                            it.copy(title = "New")
                        } else {
                            it
                        }
                    },
                )
            }
            assertEquals("New", db.library().work(1, 7)!!.title)
            assertTrue(changed.any { it.trim().startsWith("UPDATE") || it.trim().startsWith("INSERT") })
        }

    @Test fun `what an answer leaves out is kept, also when nothing else changed`() =
        runBlocking {
            val known = work(1).copy(genres = ",fantasy,", language = "en", addedAt = 5, authorSort = "Writer, 1")
            db.library().upsertWorks(listOf(known))
            db.library().upsertWorks(listOf(work(1, cachedAt = 9)))
            assertEquals(known, db.library().work(1, 1))

            db.library().upsertWorks(listOf(work(1, title = "Other", cachedAt = 9)))
            assertEquals(
                known.copy(title = "Other", cachedAt = 9, sortTitle = "other", searchText = "other  writer 1"),
                db.library().work(1, 1),
            )
        }

    @Test fun `a folder list asks for the sizes once, however many folders there are`() =
        runBlocking {
            val personal = db.personal()
            for (id in 1L..40L) {
                personal.upsertCollection(
                    CollectionEntity(1, id, null, "Folder $id", null, "folder", false, "private", null, null, id, 1, 1, false),
                )
            }
            personal.upsertCollectionWorkRows((1L..3L).map { CollectionWorkEntity(1, 2, it, it, 1, 1, deleted = it == 3L) })
            val api = TestHttp(listOf(fake.baseUrl)).api(fake.baseUrl)
            val folders =
                FolderRepository(personal, db.library(), SyncWriter(Outbox(db.outbox()), 1, 7), api, Mappers(1, api, ApiJson))
            var sizes = emptyMap<Long, Int>()
            val queries =
                counted.during("collection_works") { sizes = folders.observeFolders().first().associate { it.id to it.workCount } }
            assertEquals(1, queries.size)
            assertEquals(2, sizes.getValue(2))
            assertEquals(0, sizes.getValue(1))
        }
}
