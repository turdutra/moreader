package app.moreader.shelves

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import androidx.paging.testing.asSnapshot
import app.moreader.data.api.ApiJson
import app.moreader.data.db.CollectionEntity
import app.moreader.data.db.WorkDetailEntity
import app.moreader.data.db.WorkEntity
import app.moreader.data.library.FilterFacts
import app.moreader.data.library.FilterOptions
import app.moreader.data.library.KeptAnswer
import app.moreader.data.library.LibraryFilter
import app.moreader.data.library.LibrarySort
import app.moreader.data.library.SavedRule
import app.moreader.data.library.ShelfLibrary
import app.moreader.data.library.SortKey
import app.moreader.data.library.filterFromRules
import app.moreader.data.library.onShelves
import app.moreader.data.model.ItemKind
import app.moreader.data.repo.LibraryRepository
import app.moreader.data.repo.Mappers
import app.moreader.data.sync.Folder
import app.moreader.support.AccountFixture
import app.moreader.support.FakeServer
import app.moreader.support.Json
import app.moreader.support.services
import app.moreader.ui.detail.WorkDetailViewModel
import app.moreader.ui.library.LibraryView
import app.moreader.ui.library.LibraryViewModel
import app.moreader.ui.library.VolatileViewStore
import app.moreader.ui.library.mostUsed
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

/** Shelves and one filter (ADR 0036): the rules, what the phone answers by itself, and the Library's view model. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
class ShelvesTest {
    @get:Rule val folder = TemporaryFolder()
    private val fake = FakeServer()
    private lateinit var a: AccountFixture
    private val models = mutableListOf<ViewModel>()

    @Before fun setUp() {
        Dispatchers.setMain(Dispatchers.Unconfined)
        fake.start()
        a = AccountFixture(fake, folder.newFolder("files"))
    }

    @After fun tearDown() {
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

    private val ebooks = setOf(ItemKind.Epub, ItemKind.Pdf, ItemKind.Mobi, ItemKind.Fb2)

    private fun work(
        id: Long,
        title: String = "Book $id",
    ) = WorkEntity(
        serverId = 1,
        id = id,
        title = title,
        subtitle = null,
        contributorsJson = "[]",
        coverPath = null,
        kinds = ",epub,",
        missing = false,
        ratingHalfStars = null,
        readStatus = null,
        seriesId = null,
        seriesName = null,
        seriesIndex = null,
        sortTitle = Mappers.sortKey(title),
        searchText = Mappers.searchText(title, null, emptyList()),
        cachedAt = 0,
    )

    private fun repository() = LibraryRepository(a.session(), a.api, a.db, onUnauthorized = {}, clock = { a.now })

    private suspend fun detail(
        id: Long,
        tags: String,
        at: Long,
    ) = a.db.library().upsertDetail(
        WorkDetailEntity(1, id, null, null, null, null, null, cachedAt = at, tagsJson = tags),
    )

    private suspend fun viewModel(
        shelves: Boolean,
        filter: String = "null",
        store: VolatileViewStore = VolatileViewStore(),
    ): LibraryViewModel {
        fake.json(
            "GET",
            "/api/v1/info",
            """{"name":"s","version":"1","setup_required":false,"features":{"library_entries":true,"shelves":$shelves}}""",
        )
        fake.json("GET", "/api/v1/me/settings", """{"dictionaries":[],"setup_done":true,"library_filter":$filter}""")
        fake.json("GET", "/api/v1/facets", """{"genres":[],"formats":[],"languages":[]}""")
        val services = a.services()
        services.settings.refresh()
        services.filters!!.refresh()
        return LibraryViewModel(
            repository(),
            viewStore = store,
            filters = services.filters,
            account = "1:7",
            library = ShelfLibrary(a.folders, a.db, a.api, a.serverId, a.userId),
        ).also { models += it }
    }

    private suspend fun <T> kotlinx.coroutines.flow.Flow<T>.until(check: (T) -> Boolean): T = withTimeout(10_000) { first(check) }

    // ---- the rules ----

    @Test fun `shelves and tags are asked of the server at the top level and answered alike by the phone`() {
        val filter = LibraryFilter(shelves = setOf(3, -1), tags = setOf("Sea", "war"))

        assertEquals(
            """{"all":[{"in_collection":[3]},{"tag":["Sea","war"]}]}""",
            filter.serverFilter().toString(),
        )
        assertTrue(filter.localOnly)
        val facts = FilterFacts(listOf(ItemKind.Epub), shelves = listOf(-1), tags = listOf("SEA"))
        assertTrue("ASCII case is ignored", filter.matches(facts))
        assertFalse(filter.matches(facts.copy(shelves = emptyList())))
        assertFalse(filter.matches(facts.copy(tags = listOf("Séa"))))
    }

    @Test fun `some of the ebook formats mean Ebook, which counts as one choice`() {
        val filter = LibraryFilter(formats = setOf(ItemKind.Pdf, ItemKind.Audio)).withEbooks()

        assertEquals(ebooks + ItemKind.Audio, filter.formats)
        assertEquals(2, filter.shelvedCount)
        assertTrue(filter.matches(FilterFacts(listOf(ItemKind.Mobi))))
        assertEquals(LibraryFilter.NONE, LibraryFilter.NONE.withEbooks())
    }

    @Test fun `a saved filter shows as ticks when the sheet can say all of it`() {
        val filter = LibraryFilter(formats = ebooks, genres = setOf("war"), tags = setOf("Sea"), shelves = setOf(4))

        assertEquals(filter, filterFromRules(filter.serverFilter().toString()))
        assertEquals(LibraryFilter(tags = setOf("Sea")), filterFromRules("""{"tag":"Sea"}"""))
        assertNull("a field the sheet lacks", filterFromRules("""{"all":[{"author":"x"}]}"""))
        assertNull("not all of the ebooks", filterFromRules("""{"all":[{"kind":["epub"]}]}"""))
        assertNull("either of two fields", filterFromRules("""{"any":[{"tag":"a"},{"genre":"war"}]}"""))
    }

    @Test fun `a folder inside another is a shelf with its path as its name`() {
        val folders =
            listOf(
                Folder(1, null, "Fiction", null, false, false, 0, false),
                Folder(2, 1, "Fantasy", null, false, false, 3, false),
                Folder(3, null, "Saved", null, false, true, 0, false, "{}"),
            )

        val shelves = ShelfLibrary.shelvesOf(folders)

        assertEquals(listOf("Fiction", "Fiction / Fantasy"), shelves.map { it.name })
        assertEquals(listOf(false, true), shelves.map { it.parentId != null })
    }

    @Test fun `a shelf that is gone is left out and one made here takes the server's id`() {
        val filter = LibraryFilter(shelves = setOf(-1, 5, 9))

        assertEquals(setOf(12L, 5L), filter.onShelves(known = setOf(12, 5), created = mapOf(-1L to 12L), synced = true).shelves)
        assertEquals(
            "before a first pull nothing is known to be gone",
            setOf(5L, 9L),
            filter.onShelves(emptySet(), emptyMap(), false).shelves,
        )
    }

    @Test fun `the few that show are the ones filtered by most here, then those of most books`() {
        val books = mapOf("a" to 9L, "b" to 5L, "c" to 1L, "d" to 7L)

        assertEquals(listOf("c", "a", "d", "b"), mostUsed(books.keys.toList(), { if (it == "c") 2 else 0 }, books::getValue))
    }

    // ---- without the server ----

    @Test fun `a tag and a shelf say the same without the server as with it`() =
        runBlocking {
            a.db.library().putWorks((1L..4L).map { work(it) })
            val shelf = a.folders.createShelf("Trip", listOf(1, 2, 4))
            fake.json("GET", "/api/v1/library/ids", """{"total":3,"ids":[1,2,3]}""")
            a.now = 100
            val repo = repository()
            val filter = LibraryFilter(tags = setOf("sea"), shelves = setOf(shelf))
            assertFalse("never asked", repo.membership(filter).complete)

            repo.keepAnswers(filter.tags)
            fake.server.close()

            assertEquals(listOf(1L, 2L), repo.cachedIds(null, filter))
            assertTrue(repo.membership(filter).complete)
            // A page asked for since then knows better: one lost the tag, one got it.
            detail(1, "[]", at = 200)
            detail(4, """["Sea"]""", at = 200)
            assertEquals(listOf(2L, 4L), repo.cachedIds(null, filter))
            // What was opened before the answer does not overrule it.
            detail(2, "[]", at = 50)
            assertEquals(listOf(2L, 4L), repo.cachedIds(null, filter))
        }

    @Test fun `a saved filter with rules of its own is answered from what the server last said`() =
        runBlocking {
            a.db.library().putWorks((1L..3L).map { work(it) })
            a.db.journal().upsertCache(KeptAnswer(1, listOf(2)).row(1, KeptAnswer.ruleKey(8)))
            val filter = LibraryFilter(rule = SavedRule(8, "By her", """{"author":"x"}"""))

            assertEquals(listOf(2L), repository().cachedIds(null, filter))
        }

    private fun collection(
        id: Long,
        name: String,
        parent: Long?,
        kind: String = "folder",
    ) = CollectionEntity(1, id, parent, name, null, kind, false, "private", null, null, 0, 1, 1, false)

    private fun info(
        id: Long,
        parent: Long?,
    ) = """{"id":$id,"name":"n$id",${parent?.let { "\"parent_id\":$it," }.orEmpty()}"kind":"folder","ordered":false,""" +
        """"visibility":"private","position":0,"owner":"a","mine":true,"created_at":1,"updated_at":1}"""

    /** "Fiction" (1) holding "Fantasy" (2), which holds "Epic" (3), and a saved filter (4). */
    private suspend fun nested() {
        for (row in listOf(collection(1, "Fiction", null), collection(2, "Fantasy", 1), collection(3, "Epic", 2))) {
            a.db.personal().upsertCollection(row)
        }
        a.db.personal().upsertCollection(collection(4, "Saved", 1, kind = "smart"))
        a.db.library().putWorks(listOf(work(1)))
        a.folders.addWorks(1, listOf(1))
        a.drain()
    }

    private suspend fun left() = a.folders
        .observeFolders()
        .first()
        .associate { it.id to it.parentId }

    @Test fun `renaming a folder inside another takes it to the top`() =
        runBlocking {
            nested()

            a.folders.renameShelf(3, "Long ones")

            assertEquals(mapOf(1L to null, 2L to 1L, 3L to null, 4L to 1L), left())
        }

    @Test fun `deleting a shelf offline deletes no other, and the server moves them before it deletes`() =
        runBlocking {
            fake.json("POST", "/api/v1/collections/1/works", """{"added":1}""")
            nested()
            fake.broken = app.moreader.support.Broken.Closed

            a.folders.deleteShelf(1)

            assertEquals(mapOf(2L to null, 3L to 2L, 4L to null), left())
            a.drain()

            fake.broken = null
            fake.requests.clear()
            // Another device put one more inside: it is moved out too.
            fake.json("GET", "/api/v1/collections", "[${info(1, null)},${info(2, 1)},${info(3, 2)},${info(4, 1)},${info(5, 1)}]")
            for (id in listOf(2, 4, 5)) fake.json("POST", "/api/v1/collections/$id/move", info(id.toLong(), null))
            fake.on("DELETE", "/api/v1/collections/1") {
                mockwebserver3.MockResponse
                    .Builder()
                    .code(204)
                    .build()
            }
            a.drain()

            assertEquals(
                listOf(
                    "GET /api/v1/collections",
                    "POST /api/v1/collections/2/move",
                    "POST /api/v1/collections/4/move",
                    "POST /api/v1/collections/5/move",
                    "DELETE /api/v1/collections/1",
                ),
                fake.requests.map { "${it.method} ${it.url.encodedPath}" },
            )
        }

    @Test fun `a move the server refuses stops the delete, and the shelf is back with its books`() =
        runBlocking {
            fake.json("POST", "/api/v1/collections/1/works", """{"added":1}""")
            nested()
            fake.json("GET", "/api/v1/collections", "[${info(1, null)},${info(2, 1)}]")
            fake.json("POST", "/api/v1/collections/2/move", """{"error":"conflict","message":"no"}""", 409)

            a.folders.deleteShelf(1)
            a.drain()

            assertFalse(fake.requests.any { it.method == "DELETE" })
            assertTrue(1L in left())
            assertEquals(
                1,
                a.folders
                    .observeFolders()
                    .first()
                    .first { it.id == 1L }
                    .workCount,
            )
        }

    @Test fun `a move that fails for now keeps the delete back`() =
        runBlocking {
            fake.json("POST", "/api/v1/collections/1/works", """{"added":1}""")
            nested()
            fake.json("GET", "/api/v1/collections", "[${info(1, null)},${info(2, 1)}]")
            fake.json("POST", "/api/v1/collections/2/move", """{"error":"internal","message":"no"}""", 500)

            a.folders.deleteShelf(1)
            a.drain()

            assertFalse(fake.requests.any { it.method == "DELETE" })
            assertTrue("still waiting", ShelfLibrary(a.folders, a.db, a.api, 1, 7).waiting.first())
        }

    @Test fun `a saved filter that names a shelf that is gone shows nothing rather than more`() {
        val saved = LibraryFilter(shelves = setOf(4, 9), savedFrom = true)

        val now = saved.onShelves(known = setOf(4), created = emptyMap(), synced = true)

        assertTrue(now.shelfGone)
        assertFalse(now.matches(FilterFacts(listOf(ItemKind.Epub), shelves = listOf(4))))
        // The default filter leaves it out, as the server does.
        assertFalse(saved.copy(savedFrom = false).onShelves(setOf(4), emptyMap(), true).shelfGone)
        val rules = LibraryFilter(rule = SavedRule(1, "x", """{"any":[{"in_collection":[9]},{"author":"y"}]}"""))
        assertTrue(rules.onShelves(setOf(4), emptyMap(), true).shelfGone)
    }

    @Test fun `a shelf made without the server filters at once and keeps its books when the server has it`() =
        runBlocking {
            a.db.library().putWorks(listOf(work(1), work(2)))
            fake.broken = app.moreader.support.Broken.Closed
            val shelf = a.folders.createShelf("Trip", listOf(2))
            val repo = repository()

            assertEquals(listOf(2L), repo.works(null, LibraryFilter(shelves = setOf(shelf))).asSnapshot().map { it.id })
            assertTrue(ShelfLibrary(a.folders, a.db, a.api, 1, 7).waiting.first())

            fake.broken = null
            val made =
                """{"id":12,"name":"Trip","kind":"folder","ordered":false,"visibility":"private","position":0,""" +
                    """"owner":"a","mine":true,"created_at":1,"updated_at":1}"""
            fake.json("POST", "/api/v1/collections", made, 201)
            fake.json("POST", "/api/v1/collections/12/works", """{"added":1}""")
            a.drain()

            val filter = LibraryFilter(shelves = setOf(shelf)).onShelves(setOf(12), a.folders.createdIds.first(), true)
            assertEquals(setOf(12L), filter.shelves)
            assertEquals(listOf(2L), repo.cachedIds(null, filter))
        }

    // ---- the view model ----

    @Test fun `an older server keeps the folders view and the six formats`() =
        runBlocking {
            val vm = viewModel(shelves = false, filter = """{"formats":["epub"]}""", store = VolatileViewStore(LibraryView.Folders))
            vm.filter.until { it.formats.isNotEmpty() }

            assertFalse(vm.shelved.value)
            assertEquals(LibraryView.Folders, vm.view.value)
            assertEquals(setOf(ItemKind.Epub), vm.filter.value.formats)
        }

    @Test fun `when everything is pulled anew the Library stays the one with shelves`() =
        runBlocking {
            val vm = viewModel(shelves = true)
            vm.shelved.until { it }
            vm.entries.until { it == true }

            // The server asks for that whenever what a user may see was changed.
            a.db.personal().wipeMirrors(1)

            val filters = a.services().filters!!
            assertEquals(true, filters.shelved.first())
            assertEquals("also at the next start, without the server", true, filters.entries.first())
            assertTrue(vm.shelved.value)
        }

    @Test fun `with shelves the Library is one list and an old stored default counts as Ebook`() =
        runBlocking {
            val vm = viewModel(shelves = true, filter = """{"formats":["epub","pdf"]}""", store = VolatileViewStore(LibraryView.Folders))
            vm.filter.until { it.formats == ebooks }

            assertEquals(LibraryView.Books, vm.view.value)
            assertEquals(1, vm.filter.value.shelvedCount)
            assertFalse(vm.changed.value)
        }

    @Test fun `what is filtered by is counted, on this phone`() =
        runBlocking {
            val store = VolatileViewStore()
            val vm = viewModel(shelves = true, store = store)
            vm.shelved.until { it }

            vm.showGenre("war")
            vm.showGenre("war")
            vm.clearFilter()
            vm.showGenre("war")

            assertEquals(mapOf(FilterOptions.useKey("war") to 2), store.useCounts("1:7"))
        }

    @Test fun `My order is offered for one reading list alone, and its books move there`() =
        runBlocking {
            a.db.library().putWorks(listOf(work(1), work(2), work(3)))
            val list = a.folders.create("Next", null, ordered = true)
            val other = a.folders.create("Other", null)
            a.folders.addWorks(list, listOf(3, 1, 2))
            fake.json("GET", "/api/v1/library", """{"total":0,"work_total":0,"limit":50,"offset":0,"items":[]}""")
            val vm = viewModel(shelves = true)
            vm.shelved.until { it }

            vm.showShelf(other)
            vm.filter.until { it.shelves == setOf(other) }
            assertNull(vm.myOrderShelf.value)

            vm.showShelf(list)
            vm.myOrderShelf.until { it == list }
            vm.chooseSort(SortKey.Shelf)
            vm.sort.until { it.key == SortKey.Shelf }
            val order = vm.shelfOrder.until { it?.books?.size == 3 }!!
            assertEquals(listOf(3L, 1L, 2L), order.books.map { it.id })

            vm.moveInShelf(2, -1)
            vm.shelfOrder.until { it?.books?.map { book -> book.id } == listOf(3L, 2L, 1L) }

            // Another shelf beside it: the order is no longer that of one list.
            vm.applyFilter(LibraryFilter(shelves = setOf(list, other)))
            vm.sort.until { it == LibrarySort.DEFAULT }
            assertNull(vm.shelfOrder.until { it == null })
        }

    @Test fun `a saved filter whose shelf is gone is not applied`() =
        runBlocking {
            a.db.personal().upsertSyncState(
                app.moreader.data.db
                    .SyncStateEntity(1, 7, 0, 0, lastSyncAt = 1),
            )
            val vm = viewModel(shelves = true)
            vm.shelved.until { it }

            vm.applySaved(
                app.moreader.data.library
                    .SavedFilter(8, "Trip books", """{"all":[{"in_collection":[9]}]}"""),
            )

            assertEquals("Trip books", vm.goneFilter.until { it != null })
            assertEquals(LibraryFilter.NONE, vm.filter.value)
        }

    // ---- correcting genres and tags ----

    @Test fun `a correction sends only what changed, and As found only the unlock`() =
        runBlocking {
            val bodies = mutableListOf<String>()
            val answer =
                """{"id":1,"title":"T","genres":["war"],"tags":["a"],"authors":[],"items":[],"library_ids":[],""" +
                    """"hidden":false,"collections":[],"locked_fields":[],"can_identify":true,"created_at":1,"updated_at":1}"""
            fake.json("GET", "/api/v1/works/1", answer)
            fake.on("PATCH", "/api/v1/works/1") { request ->
                bodies += request.body!!.utf8()
                FakeServer.jsonResponse(answer)
            }
            val vm = WorkDetailViewModel(repository(), 1).also { models += it }

            vm.saveAbout(listOf("war"), null)
            vm.state.until { it.about.done == 1 }
            vm.saveAbout(null, null, asFound = true)
            vm.state.until { it.about.done == 2 }
            vm.saveAbout(null, null)

            assertEquals(listOf("""{"genres":["war"]}""", """{"unlock":["genres","tags"]}"""), bodies)
            assertEquals(
                listOf("war"),
                ApiJson.decodeFromString<List<String>>(
                    a.db
                        .library()
                        .observeDetail(1, 1)
                        .first()!!
                        .genresJson,
                ),
            )
        }
}
