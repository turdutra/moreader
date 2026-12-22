package app.moreader.phone

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import app.moreader.data.db.DownloadEntity
import app.moreader.data.db.HiddenLibraryEntity
import app.moreader.data.db.HiddenWorkEntity
import app.moreader.data.db.ItemEntity
import app.moreader.data.db.WorkEntity
import app.moreader.data.download.DownloadState
import app.moreader.data.library.LibraryFilter
import app.moreader.data.model.ItemKind
import app.moreader.data.phone.LocalBooks
import app.moreader.data.phone.LocalBooks.Companion.matching
import app.moreader.data.phone.Media3AudioTags
import app.moreader.data.phone.PhoneBooks
import app.moreader.data.phone.PhoneIds
import app.moreader.data.repo.BookCache
import app.moreader.data.repo.LibraryRepository
import app.moreader.data.repo.PhoneCopies
import app.moreader.support.AccountFixture
import app.moreader.support.FakeServer
import app.moreader.support.PhoneFixtures
import app.moreader.support.services
import app.moreader.ui.library.LibraryViewModel
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.setMain
import kotlinx.coroutines.withTimeout
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import java.io.File
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

/** What the Library lists from this phone (ADR 0024): Room only, never the server. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
class LocalBooksTest {
    @get:Rule val folder = TemporaryFolder()
    private val fake = FakeServer()
    private val hang = CountDownLatch(1)
    private lateinit var a: AccountFixture
    private lateinit var books: PhoneBooks
    private lateinit var local: LocalBooks
    private val context: Context = ApplicationProvider.getApplicationContext()

    @Before fun setUp() {
        Dispatchers.setMain(Dispatchers.Unconfined)
        // A server that takes the request and never answers.
        for (path in listOf("/api/v1/works", "/api/v1/continue")) {
            fake.on("GET", path) {
                hang.await(30, TimeUnit.SECONDS)
                FakeServer.jsonResponse("[]", 503)
            }
        }
        fake.start()
        a = AccountFixture(fake, folder.newFolder("files"))
        books = PhoneBooks(a.filesDir, a.db, Media3AudioTags(context), pdfCover = { null })
        local = a.services(books).localBooks!!
    }

    @After fun tearDown() {
        hang.countDown()
        Dispatchers.resetMain()
        a.close()
        fake.stop()
    }

    private fun work(
        id: Long,
        title: String,
        kinds: String,
        libraries: String = "",
    ) = WorkEntity(
        a.serverId,
        id,
        title,
        null,
        "[]",
        null,
        kinds,
        false,
        null,
        null,
        null,
        null,
        null,
        title.lowercase(),
        title.lowercase(),
        0,
        libraryIds = libraries,
    )

    private fun download(
        item: Long,
        work: Long,
        kind: String,
        title: String,
        state: String = DownloadState.COMPLETE,
    ) = DownloadEntity(a.serverId, a.userId, item, work, kind, title, null, null, state, 10, 10, 0, null, 1, 1)

    private fun item(
        id: Long,
        work: Long,
        kind: String,
    ) = ItemEntity(a.serverId, id, work, 1, kind, 1, false, 0, null, null)

    private fun phoneBook(file: String) = runBlocking { books.import(listOf(PhoneFixtures.source(file)), 0, 0, false).added.single() }

    private fun downloaded() =
        runBlocking {
            a.db.library().upsertWorks(listOf(work(1, "Dune", ",epub,"), work(2, "Emma", ",audio,"), work(3, "Zeta", ",epub,")))
            a.db.downloads().upsert(download(11, 1, "epub", "Dune"))
            a.db.downloads().upsert(download(21, 2, "audio", "Emma"))
            // Still on its way: not on the phone yet.
            a.db.downloads().upsert(download(31, 3, "epub", "Zeta", DownloadState.QUEUED))
        }

    private fun titles(list: List<app.moreader.data.model.WorkSummary>) = list.map { it.title }

    @Test fun `on this phone lists complete downloads and phone books by title, with search and chips`() =
        runBlocking {
            downloaded()
            phoneBook("book.epub")
            phoneBook("book.mobi")

            val all = local.onThisPhone().first()

            assertEquals(listOf("A MOBI from the phone", "Dune", "Emma", "The Phone & the Book"), titles(all))
            assertEquals(listOf("A MOBI from the phone", "The Phone & the Book"), titles(all.matching("the PHONE")))
            assertEquals(listOf("Emma"), titles(all.matching("", LibraryFilter(formats = setOf(ItemKind.Audio)))))
            assertEquals(listOf("Dune", "The Phone & the Book"), titles(all.matching("", LibraryFilter(formats = setOf(ItemKind.Epub)))))
            assertEquals(emptyList<String>(), titles(all.matching("zeta")))
            // Phone books have their own (negative) ids and server books keep theirs.
            assertEquals(setOf(1L, 2L), all.map { it.id }.filter { it > 0 }.toSet())
            assertTrue(all.filter { it.id < 0 }.all { PhoneIds.isPhone(it.id) })
        }

    @Test fun `a book that was only opened is listed as a temporary copy until it leaves the cache`() =
        runBlocking {
            downloaded()
            a.db.library().upsertItems(listOf(item(11, 1, "epub"), item(31, 3, "epub"), item(32, 3, "audio")))
            val cache = BookCache.dirFor(context.cacheDir, a.serverId).also { it.mkdirs() }
            // Dune is downloaded too; of Zeta only the ebook is here; 99 is a file of a book Room does not know.
            for (name in listOf("11-1-5.epub", "31-2-5.epub", "31-2-5.epub.etag", "99-3-5.epub")) File(cache, name).writeText("x")
            BookCache.changed()

            val listed = withTimeout(5_000) { local.onThisPhone().first { it.size == 3 } }
            assertEquals(listOf("Dune" to false, "Emma" to false, "Zeta" to true), listed.map { it.title to it.temporary })
            assertEquals(listOf("Zeta"), titles(listed.matching("", LibraryFilter(onPhone = true, formats = setOf(ItemKind.Epub)))).drop(1))
            assertEquals(listOf(ItemKind.Epub), listed.last().kinds)

            BookCache.clear(context.cacheDir)
            assertEquals(listOf("Dune", "Emma"), titles(withTimeout(5_000) { local.onThisPhone().first { it.size == 2 } }))
        }

    @Test fun `a book is marked as downloaded or as a temporary copy, never both`() =
        runBlocking {
            downloaded()
            a.db.library().upsertItems(listOf(item(11, 1, "epub"), item(31, 3, "epub")))
            val dir = folder.newFolder("books")
            for (name in listOf("11-1-5.epub", "31-2-5.epub", "31-2-5.epub.part")) File(dir, name).writeText("x")
            val library =
                LibraryRepository(a.session(), a.api, a.db, onUnauthorized = {}, downloads = a.services(books).downloads, booksDir = dir)

            assertEquals(PhoneCopies(downloaded = setOf(1, 2), temporary = setOf(3)), library.copies().first())
        }

    @Test fun `the series of the books on the phone, whatever is not known of them`() =
        runBlocking {
            a.db.library().upsertWorks(
                listOf(
                    work(1, "Akira 1", ",comic,").copy(seriesId = 4),
                    work(2, "Berserk 1", ",comic,").copy(seriesId = 5),
                    work(3, "Dune", ",epub,"),
                ),
            )
            val library = LibraryRepository(a.session(), a.api, a.db, onUnauthorized = {})

            assertEquals(setOf(4L), library.seriesOf(setOf(1, 3, 77, -9)))
            assertEquals(emptySet<Long>(), library.seriesOf(emptySet()))
        }

    @Test fun `a book is listed once when its link has made the server's download`() =
        runBlocking {
            val row = phoneBook("book.epub")
            a.db.downloads().upsert(download(41, 9, "epub", "Linked title"))
            books.setLinked(PhoneIds.itemId(row.id), a.serverId, 41)

            assertEquals(emptyList<String>(), titles(local.phoneBooks().first()))
            assertEquals(listOf("Linked title"), titles(local.onThisPhone().first()))

            // The download is gone again (removed, or access lost): the phone's copy is the book.
            a.db.downloads().delete(a.serverId, a.userId, 41)
            assertEquals(listOf("The Phone & the Book"), titles(local.phoneBooks().first()))
        }

    @Test fun `the chip lists the books at once while the server never answers`() =
        runBlocking {
            downloaded()
            phoneBook("book.epub")
            val library =
                LibraryViewModel(LibraryRepository(a.session(), a.api, a.db, onUnauthorized = {}), local = local)

            library.showOnPhone()
            val scope = CoroutineScope(SupervisorJob())
            try {
                scope.launch { library.onThisPhone.collect {} }
                val listed = withTimeout(5_000) { library.onThisPhone.first { it.isNotEmpty() } }

                assertEquals(listOf("Dune", "Emma", "The Phone & the Book"), titles(listed))
                library.onQueryChange("emma")
                assertEquals(listOf("Emma"), titles(withTimeout(5_000) { library.onThisPhone.first { it.size == 1 } }))
            } finally {
                scope.cancel()
            }
        }

    @Test fun `hidden books and books only in unticked libraries are left out unless Show hidden is on`() =
        runBlocking {
            a.db.library().upsertWorks(
                listOf(
                    work(1, "Dune", ",epub,", ",1,"),
                    work(2, "Emma", ",epub,", ",5,"),
                    work(3, "Fable", ",epub,", ",1,5,"),
                    work(4, "Gone", ",epub,", ",1,"),
                ),
            )
            for ((item, id, title) in listOf(
                Triple(11L, 1L, "Dune"),
                Triple(21L, 2L, "Emma"),
                Triple(31L, 3L, "Fable"),
                Triple(41L, 4L, "Gone"),
            )) {
                a.db.downloads().upsert(download(item, id, "epub", title))
            }
            // Gone is hidden by the user; library 5 is unticked, which takes Emma (only there) and not Fable (also in 1).
            a.db.personal().upsertHidden(HiddenWorkEntity(a.serverId, 4, 1, 1, false))
            a.db.visibility().upsertHiddenLibraries(listOf(HiddenLibraryEntity(a.serverId, 5)))
            phoneBook("book.epub")

            assertEquals(listOf("Dune", "Fable", "The Phone & the Book"), titles(local.onThisPhone().first()))
            assertEquals(
                listOf("Dune", "Emma", "Fable", "Gone", "The Phone & the Book"),
                titles(local.onThisPhone(includeHidden = true).first()),
            )
        }

    @Test fun `the chip follows the Show hidden chip`() =
        runBlocking {
            a.db.library().upsertWorks(listOf(work(1, "Dune", ",epub,"), work(4, "Gone", ",epub,")))
            a.db.downloads().upsert(download(11, 1, "epub", "Dune"))
            a.db.downloads().upsert(download(41, 4, "epub", "Gone"))
            a.db.personal().upsertHidden(HiddenWorkEntity(a.serverId, 4, 1, 1, false))
            val library = LibraryViewModel(LibraryRepository(a.session(), a.api, a.db, onUnauthorized = {}), local = local)
            library.showOnPhone()
            val scope = CoroutineScope(SupervisorJob())
            try {
                scope.launch { library.onThisPhone.collect {} }
                assertEquals(listOf("Dune"), titles(withTimeout(5_000) { library.onThisPhone.first { it.isNotEmpty() } }))

                library.applyFilter(library.filter.value.copy(showHidden = true))

                assertEquals(listOf("Dune", "Gone"), titles(withTimeout(5_000) { library.onThisPhone.first { it.size == 2 } }))
            } finally {
                scope.cancel()
            }
        }
}
