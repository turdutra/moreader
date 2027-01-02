package app.moreader.instep

import androidx.lifecycle.viewModelScope
import app.moreader.data.db.ItemEntity
import app.moreader.data.instep.InStepOffers
import app.moreader.data.instep.InStepStore
import app.moreader.data.instep.VoiceStore
import app.moreader.data.model.ItemKind
import app.moreader.data.repo.BookRepository
import app.moreader.feature.reader.ReaderPage
import app.moreader.feature.reader.prefs.ReaderPrefs
import app.moreader.feature.reader.prefs.ReaderPrefsStore
import app.moreader.support.AccountFixture
import app.moreader.support.FakePlayback
import app.moreader.support.FakeServer
import app.moreader.ui.reader.ReaderLoad
import app.moreader.ui.reader.ReaderViewModel
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.job
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.setMain
import kotlinx.coroutines.withTimeout
import mockwebserver3.MockResponse
import okio.Buffer
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import java.io.File

/** What an ebook with an audiobook asks the server for beside itself: each thing once, and after its first page. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
class OpeningAsksTest {
    @get:Rule val folder = TemporaryFolder()
    private val fake = FakeServer()
    private val saves = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private lateinit var a: AccountFixture
    private lateinit var model: ReaderViewModel

    @Before fun setUp() {
        Dispatchers.setMain(Dispatchers.Unconfined)
        fake.start()
        a = AccountFixture(fake, folder.newFolder("files"))
        val book = ByteArray(5_000) { it.toByte() }
        fake.json(
            "GET",
            "/api/v1/items/1/files",
            """[{"id":11,"path":"B.epub","size":5000,"missing":false,"content_type":"application/epub+zip","content_url":"/x"}]""",
        )
        fake.on("GET", "/api/v1/files/11/content") {
            MockResponse
                .Builder()
                .code(200)
                .body(Buffer().write(book))
                .build()
        }
        place(1, """{"href":"a.xhtml","locations":{"progression":0.0,"totalProgression":0.0}}""", seconds = null, at = 5)
        place(2, """{"position_s":930.0}""", seconds = 930.0, at = 10)
        fake.json(
            "GET",
            "/api/v1/works/7/in-step",
            """{"level":2,"ebook_item_id":1,"audio_item_id":2,"chapters":["a.xhtml"],"made_at":1,
               "anchors":[[0,0,0],[3000,0,1]],"titles":[{"seconds":0,"title":"One"}]}""",
        )
        runBlocking {
            a.db.library().upsertItems(
                listOf(ItemEntity(1, 1, 7, 1, "epub", 1, missing = false, addedAt = 1, durationSeconds = null, pages = null)),
            )
        }
    }

    @After fun tearDown() {
        runBlocking {
            model.viewModelScope.coroutineContext.job
                .cancelAndJoin()
            saves.coroutineContext.job.cancelAndJoin()
        }
        Dispatchers.resetMain()
        fake.stop()
    }

    private fun place(
        item: Long,
        locator: String,
        seconds: Double?,
        at: Int,
    ) = fake.json(
        "GET",
        "/api/v1/items/$item/progress",
        """{"item_id":$item,"locator":$locator,"percent":30.0,"position_s":$seconds,"updated_at":$at,"changed_at":$at}""",
    )

    private fun asked(path: String) = fake.requests.count { it.url.encodedPath == "/api/v1/$path" }

    @Test fun `the map is asked for once, after the first page, and the book it is of not at all`() =
        runBlocking {
            val store = InStepStore(a.api, a.db.journal(), 1, knownWork = {
                a.db
                    .library()
                    .item(1, it)
                    ?.workId
            })
            val prefs =
                object : ReaderPrefsStore {
                    override val prefs = MutableStateFlow(ReaderPrefs())

                    override suspend fun update(transform: (ReaderPrefs) -> ReaderPrefs) = Unit
                }
            model =
                ReaderViewModel(
                    BookRepository(a.api, folder.newFolder("books"), {}, progress = a.progress),
                    1,
                    ItemKind.Epub,
                    "B",
                    prefs,
                    saves,
                    inStep = InStepOffers(store, a.progress::get),
                    voiceSource = VoiceStore(a.api, store, { null }, { File(folder.root, "$it") }),
                    player = FakePlayback(),
                )
            withTimeout(10_000) { model.load.first { it is ReaderLoad.Ready } }
            assertEquals("the page has the line to itself", 0, asked("works/7/in-step"))

            model.onPage(ReaderPage("a.xhtml:0", words = 200))
            withTimeout(10_000) {
                model.inStepQuestion.first { it != null }
                model.voice!!.state.first { it.offered }
            }
            assertEquals("for the question and for Listen", 1, asked("works/7/in-step"))
            assertEquals("the phone knows which book it is", 0, asked("items/1"))
            assertEquals("nobody listens yet", 0, asked("works/7/in-step/sentences"))
            assertEquals(1, asked("items/2/progress"))
        }
}
