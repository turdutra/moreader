package app.moreader.journal

import androidx.lifecycle.viewModelScope
import app.moreader.data.journal.ImportError
import app.moreader.data.journal.ImportOptions
import app.moreader.data.journal.ImportUi
import app.moreader.data.journal.MAX_IMPORT_BYTES
import app.moreader.support.FakeServer
import app.moreader.support.TestHttp
import app.moreader.ui.journal.ImportViewModel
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
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

private const val COUNTS =
    """{"lines":1,"library":1,"new":0,"already_there":0,"unreadable":0,"nothing":0,"age_limit":0,"books":1,"reads":1,""" +
        """"reviews":0,"shelved":0,"shelves_left_out":0}"""
private const val PREVIEW = """{"source":"goodreads","counts":$COUNTS,"shelves":[],"lines":[]}"""

@OptIn(ExperimentalCoroutinesApi::class)
class ImportViewModelTest {
    private val fake = FakeServer()
    private lateinit var model: ImportViewModel
    private var changed = 0

    @Before fun setUp() {
        Dispatchers.setMain(Dispatchers.Unconfined)
        fake.start()
        val http = TestHttp(listOf(fake.baseUrl))
        model = ImportViewModel(http.api(fake.baseUrl)) { changed += 1 }
    }

    @After fun tearDown() {
        runBlocking {
            model.viewModelScope.coroutineContext.job
                .cancelAndJoin()
        }
        Dispatchers.resetMain()
        fake.stop()
    }

    private suspend fun until(condition: (ImportUi) -> Boolean): ImportUi = withTimeout(10_000) { model.state.first(condition) }

    @Test fun `the file is previewed, imported with the chosen options, and taken back`() =
        runBlocking {
            fake.json("GET", "/api/v1/me/imports", "[]")
            fake.json("POST", "/api/v1/me/imports/preview", PREVIEW)
            fake.json("POST", "/api/v1/me/imports", """{"source":"goodreads","counts":$COUNTS,"id":7}""")
            fake.json("DELETE", "/api/v1/me/imports/7", """{"reads":1,"reviews":0,"shelved":0}""")
            model.open()
            model.choose { "Title,Author".toByteArray() }
            until { it.preview != null && it.busy == null }
            model.options(ImportOptions(shelves = false))
            until { !it.options.shelves && it.busy == null }
            model.start()
            until { it.result?.id == 7L && it.busy == null }
            assertEquals(1, changed)

            val sent = fake.requests.last { it.method == "POST" }
            assertEquals("false", sent.url.queryParameter("shelves"))
            assertEquals("true", sent.url.queryParameter("reviews"))
            assertEquals("Title,Author", sent.body?.utf8())
            assertTrue(sent.headers["Content-Type"].orEmpty().startsWith("text/csv"))

            model.undo(7)
            until { it.undone }
            assertEquals(2, changed)
        }

    @Test fun `a file that is too big is not sent, and an old server or no server is said`() =
        runBlocking {
            model.choose { ByteArray(MAX_IMPORT_BYTES + 1) }
            until { it.error == ImportError.TooBig }
            assertEquals(0, fake.requests.size)
            // No route for the imports: the server is older than they are.
            model.open()
            until { it.error == ImportError.NotSupported }
            fake.stop()
            model.choose { "Title".toByteArray() }
            until { it.error == ImportError.Offline }
            assertEquals(0, changed)
        }

    @Test fun `the file goes with the dialog`() =
        runBlocking {
            fake.json("POST", "/api/v1/me/imports/preview", PREVIEW)
            model.choose { "Title".toByteArray() }
            until { it.preview != null && it.busy == null }
            model.close()
            // With the file at hand another choice would be previewed, and it could be sent.
            model.options(ImportOptions(shelves = false))
            model.start()
            assertEquals(null, model.state.value.busy)
            assertEquals(1, fake.requests.size)
        }
}
