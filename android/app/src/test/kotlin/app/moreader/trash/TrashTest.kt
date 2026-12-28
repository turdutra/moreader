package app.moreader.trash

import app.moreader.data.api.ApiJson
import app.moreader.data.api.ItemDetailDto
import app.moreader.data.api.ItemInfoDto
import app.moreader.data.download.AdoptResult
import app.moreader.data.download.DownloadManifest
import app.moreader.data.download.ManifestFile
import app.moreader.data.model.ItemKind
import app.moreader.data.model.WorkItem
import app.moreader.data.repo.LibraryRepository
import app.moreader.data.repo.LoadError
import app.moreader.support.AccountFixture
import app.moreader.support.Broken
import app.moreader.support.FakeServer
import app.moreader.support.PlainTestApplication
import app.moreader.support.services
import app.moreader.ui.detail.DeleteChoice
import app.moreader.ui.detail.GearEntry
import app.moreader.ui.detail.WorkDetailState
import app.moreader.ui.detail.WorkDetailViewModel
import app.moreader.ui.detail.deleteChoices
import app.moreader.ui.detail.gearSections
import app.moreader.ui.trash.TrashNotice
import app.moreader.ui.trash.TrashState
import app.moreader.ui.trash.TrashViewModel
import app.moreader.ui.trash.daysLeft
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.setMain
import kotlinx.coroutines.withTimeout
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File

/** Deleting books and the trash (ADR 0030): the rules, the book page, the trash screen and the copies on the phone. */
@OptIn(ExperimentalCoroutinesApi::class)
@Config(application = PlainTestApplication::class)
@RunWith(RobolectricTestRunner::class)
class TrashTest {
    @get:Rule val folder = TemporaryFolder()
    private val fake = FakeServer()
    private lateinit var a: AccountFixture
    private lateinit var repo: LibraryRepository

    @Before fun setUp() {
        Dispatchers.setMain(Dispatchers.Unconfined)
        fake.start()
        a = AccountFixture(fake, folder.newFolder("files"))
        repo = LibraryRepository(a.session(), a.api, a.db, onUnauthorized = {}, clock = { 1_000L }, downloads = a.downloads)
        work(item(10, "epub"), item(11, "pdf"))
        files(10, "Dune/dune.epub", 100)
        files(11, "Dune/dune.pdf", 200)
    }

    @After fun tearDown() {
        Dispatchers.resetMain()
        a.close()
        fake.stop()
    }

    private fun item(
        id: Long,
        kind: String,
        deletable: Boolean = true,
    ) = """{"id":$id,"library_id":1,"kind":"$kind","files_count":1,"missing":false,"added_at":1,"deletable":$deletable}"""

    private fun work(vararg items: String) =
        fake.json(
            "GET",
            "/api/v1/works/5",
            """{"id":5,"title":"Dune","authors":[],"items":[${items.joinToString(",")}],"locked_fields":[],""" +
                """"created_at":1,"updated_at":2}""",
        )

    private fun files(
        item: Long,
        path: String,
        size: Long,
    ) = fake.json(
        "GET",
        "/api/v1/items/$item/files",
        """[{"id":$item,"path":"$path","size":$size,"content_type":"application/epub+zip","content_url":"/api/v1/files/$item/content","missing":false}]""",
    )

    private fun deleteAnswers() = fake.json("POST", "/api/v1/trash", """{"entries":[],"total_size":0}""")

    private fun model() = WorkDetailViewModel(repo, 5, a.services())

    private suspend fun WorkDetailViewModel.until(check: (WorkDetailState) -> Boolean) = withTimeout(10_000) { state.first(check) }

    private fun posted() = fake.requests.filter { it.method == "POST" && it.url.encodedPath == "/api/v1/trash" }

    @Test fun `an older server says nothing of deleting, so nothing is deletable`() {
        val old = """{"id":1,"library_id":1,"kind":"epub","files_count":1,"missing":false,"added_at":1}"""
        assertFalse(ApiJson.decodeFromString(ItemInfoDto.serializer(), old).deletable)
        assertTrue(ApiJson.decodeFromString(ItemInfoDto.serializer(), item(1, "epub")).deletable)
    }

    @Test fun `what the dialog offers`() {
        fun of(
            id: Long,
            deletable: Boolean = true,
        ) = WorkItem(id, 1, ItemKind.Epub, 1, false, 0, null, null, deletable)
        assertEquals(emptyList<DeleteChoice>(), deleteChoices(listOf(of(1, false))))
        assertEquals(listOf(DeleteChoice(listOf(1), true)), deleteChoices(listOf(of(1))))
        assertEquals(
            listOf(DeleteChoice(listOf(1, 2), true), DeleteChoice(listOf(1), false), DeleteChoice(listOf(2), false)),
            deleteChoices(listOf(of(1), of(2))),
        )
        // One format cannot be deleted: no "whole book", and the other one is one format of several.
        assertEquals(listOf(DeleteChoice(listOf(1), false)), deleteChoices(listOf(of(1), of(2, false))))
    }

    @Test fun `delete is the last entry of the gear`() {
        val sections = gearSections(admin = true, personal = true, hidden = false, hasReview = false, identify = true, delete = true)
        assertEquals(listOf(GearEntry.OpenInBrowser, GearEntry.Delete), sections.admin)
    }

    @Test fun `deleting the whole book sends every item and forgets the book`() =
        runBlocking {
            deleteAnswers()
            val model = model()
            model.until { it.deleteChoices.size == 3 }
            model.askDelete()
            val open = model.until { it.deletion?.files != null }.deletion!!
            assertEquals(listOf("Dune/dune.epub", "Dune/dune.pdf"), open.chosenFiles.map { it.path })
            model.confirmDelete()
            val done = model.until { it.deleted != null }
            assertEquals(true, done.deleted?.wholeBook)
            assertEquals("Dune", done.deleted?.title)
            assertNull(done.deletion)
            assertEquals("""{"item_ids":[10,11]}""", posted().single().body!!.utf8())
            assertNull(repo.observeWork(5).first())
        }

    @Test fun `deleting one format reloads the page without it`() =
        runBlocking {
            deleteAnswers()
            val model = model()
            model.until { it.deleteChoices.size == 3 }
            model.askDelete()
            model.until { it.deletion?.files != null }
            model.chooseDelete(2)
            assertEquals(
                listOf("Dune/dune.pdf"),
                model
                    .until { it.deletion?.selected == 2 }
                    .deletion!!
                    .chosenFiles
                    .map { it.path },
            )
            work(item(10, "epub"))
            model.confirmDelete()
            val after = model.until { it.work?.items?.size == 1 && it.deleteChoices.size == 1 }
            assertEquals("""{"item_ids":[11]}""", posted().single().body!!.utf8())
            assertFalse(after.deleted?.wholeBook == true)
        }

    @Test fun `a refusal stays in the dialog with its code`() =
        runBlocking {
            fake.json("POST", "/api/v1/trash", """{"error":"file_changed","message":"changed"}""", 409)
            val model = model()
            model.until { it.deleteChoices.isNotEmpty() }
            model.askDelete()
            model.until { it.deletion?.files != null }
            model.confirmDelete()
            val failed = model.until { it.deletion?.error != null }
            assertEquals("file_changed", (failed.deletion!!.error as LoadError.Server).code)
            assertFalse(failed.deletion!!.busy)
            assertNull(failed.deleted)
            assertEquals(2, failed.work!!.items.size)
        }

    @Test fun `without the server nothing is confirmed and nothing is queued`() =
        runBlocking {
            val model = model()
            model.until { it.deleteChoices.isNotEmpty() }
            fake.broken = Broken.BadGateway
            model.askDelete()
            val open = model.until { it.deletion?.error != null }.deletion!!
            assertEquals(LoadError.Offline, open.error)
            assertNull(open.files)
            model.confirmDelete()
            assertTrue(posted().isEmpty())
            assertTrue(
                a.db
                    .outbox()
                    .all(1, 7)
                    .isEmpty(),
            )
        }

    private suspend fun download(item: Long) {
        val source = folder.newFile("source-$item.epub").apply { writeText("a book") }
        val info = ItemDetailDto(item, 5, "Dune", emptyList(), 1, ItemKind.Epub, 1, false)
        val file = ManifestFile(item, "Dune/dune.epub", "book.epub", source.length(), "application/epub+zip")
        val manifest = DownloadManifest(item, 5, "epub", info, files = listOf(file))
        assertEquals(AdoptResult.Adopted, a.downloads.adopt(manifest, listOf(source to "book.epub"), "Dune", null, null, null))
    }

    @Test fun `a downloaded copy of a deleted book stays and stays readable`() =
        runBlocking {
            deleteAnswers()
            download(10)
            val model = model()
            model.until { it.deleteChoices.isNotEmpty() }
            model.askDelete()
            model.until { it.deletion?.files != null }
            model.confirmDelete()
            model.until { it.deleted != null }

            fake.json("GET", "/api/v1/items/10/files", """{"error":"not_found","message":"gone"}""", 404)
            // The server no longer has it: neither the check of access nor the book page takes the copy.
            assertEquals(emptyList<Long>(), a.downloads.verifyAccess())
            a.downloads.onWorkGone(5)
            a.downloads.checkForUpdates()
            val copy = a.downloads.bookFile(10)
            assertNotNull(copy)
            assertEquals("a book", File(copy!!.file.path).readText())
            assertNotNull(repo.observeWork(5).first())
        }

    @Test fun `a copy goes as before when the book was not deleted here`() =
        runBlocking {
            download(10)
            assertEquals(listOf(10L), a.downloads.verifyAccess())
        }

    @Test fun `a refused delete leaves the copy as it was`() =
        runBlocking {
            download(10)
            fake.json("POST", "/api/v1/trash", """{"error":"scan_running","message":"scan"}""", 409)
            runCatching { repo.deleteItems(listOf(10)) }
            assertEquals(listOf(10L), a.downloads.verifyAccess())
        }

    @Test fun `a deleted format stays on the page while its copy is on the phone`() =
        runBlocking {
            deleteAnswers()
            download(10)
            repo.refreshWork(5)
            repo.deleteItems(listOf(10))
            work(item(11, "pdf"))
            repo.refreshWork(5)
            assertEquals(
                setOf(10L, 11L),
                repo
                    .observeWork(5)
                    .first()!!
                    .items
                    .map { it.id }
                    .toSet(),
            )
        }

    private fun entry(
        id: Long,
        canChange: Boolean = true,
    ) = """{"id":$id,"title":"Dune","library_id":1,"library":"Books","can_change":$canChange,"files":[{"path":"a","size":3}],""" +
        """"size":3,"deleted_at":100,"expires_at":200,"deleted_by":null,"kind":"epub"}"""

    private fun trash(vararg entries: String) =
        fake.json("GET", "/api/v1/trash", """{"entries":[${entries.joinToString(",")}],"total_size":3}""")

    private suspend fun TrashViewModel.until(check: (TrashState) -> Boolean) = withTimeout(10_000) { state.first(check) }

    @Test fun `days left count a started day`() {
        assertEquals(2, daysLeft(86_401, 0))
        assertEquals(1, daysLeft(86_400, 0))
        assertEquals(0, daysLeft(10, 20))
    }

    @Test fun `the trash lists, restores and empties`() =
        runBlocking {
            trash(entry(1), entry(2, canChange = false))
            fake.json("POST", "/api/v1/trash/1/restore", """{"work_id":5,"item_id":10}""")
            fake.json("DELETE", "/api/v1/trash", """{"deleted":1,"kept":1}""")
            var restored = 0
            val model = TrashViewModel(repo) { restored++ }
            model.refresh()
            val listed = model.until { it.loaded }
            assertEquals(listOf(true, false), listed.entries.map { it.canChange })
            assertNull(listed.entries.first().deletedBy)

            trash(entry(2, canChange = false))
            model.restore(listed.entries.first())
            val after = model.until { !it.busy && it.entries.size == 1 }
            assertEquals(TrashNotice.Restored("Dune"), after.notice)
            assertEquals(1, restored)

            model.emptyTrash()
            assertEquals(TrashNotice.Kept(1), model.until { !it.busy && it.notice is TrashNotice.Kept }.notice)
        }

    @Test fun `a failed delete for good says why and reads the list again`() =
        runBlocking {
            trash(entry(1))
            fake.json("DELETE", "/api/v1/trash/1", """{"error":"library_not_writable","message":"no"}""", 409)
            val model = TrashViewModel(repo)
            model.refresh()
            val listed = model.until { it.loaded }
            model.deleteForever(listed.entries.single())
            val failed = model.until { !it.busy && it.actionError != null }
            assertEquals("library_not_writable", (failed.actionError as LoadError.Server).code)
            assertEquals(1, failed.entries.size)
        }

    @Test fun `an older server has no trash, and an unreachable one can be asked again`() =
        runBlocking {
            val old = TrashViewModel(repo)
            old.refresh()
            val answer = old.until { !it.loading }
            assertTrue(answer.unsupported)
            assertNull(answer.error)

            fake.broken = Broken.BadGateway
            val away = TrashViewModel(repo)
            away.refresh()
            assertEquals(LoadError.Offline, away.until { !it.loading }.error)
        }
}
