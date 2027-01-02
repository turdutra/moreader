package app.moreader.audio

import android.content.Context
import android.os.Looper
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.session.MediaLibraryService.MediaLibrarySession
import androidx.media3.session.MediaSession
import androidx.media3.session.SessionResult
import androidx.test.core.app.ApplicationProvider
import app.moreader.R
import app.moreader.data.db.DownloadEntity
import app.moreader.data.db.HiddenWorkEntity
import app.moreader.data.db.ItemEntity
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.db.PhoneBookEntity
import app.moreader.data.db.ProgressEntity
import app.moreader.data.db.WorkEntity
import app.moreader.data.download.DownloadManifest
import app.moreader.data.download.LocalBookFile
import app.moreader.data.download.LocalDownloads
import app.moreader.support.PlainTestApplication
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import java.io.File

/** The car's tree over Room alone, and who may see it. */
@Config(application = PlainTestApplication::class)
@RunWith(RobolectricTestRunner::class)
class CarLibraryTest {
    private val context = ApplicationProvider.getApplicationContext<Context>()
    private val db = MoreaderDatabase.inMemory(context)
    private var online = true

    private val nothingOnDisk =
        object : LocalDownloads {
            override suspend fun bookFile(itemId: Long): LocalBookFile? = null

            override suspend fun manifest(itemId: Long): DownloadManifest? = null

            override suspend fun directory(itemId: Long): File? = null
        }

    private val library = CarLibrary(db, serverId = 1, userId = 7, downloads = nothingOnDisk, online = { online })

    private fun work(
        id: Long,
        title: String,
        kinds: String = ",audio,",
        addedAt: Long = id,
        series: Long? = null,
        index: Double? = null,
    ) = WorkEntity(
        serverId = 1,
        id = id,
        title = title,
        subtitle = null,
        contributorsJson = """[{"id":1,"name":"Frank Herbert","role":"author"}]""",
        coverPath = null,
        kinds = kinds,
        missing = false,
        ratingHalfStars = null,
        readStatus = null,
        seriesId = series,
        seriesName = series?.let { "Dune Chronicles" },
        seriesIndex = index,
        sortTitle = title.lowercase(),
        searchText = "$title frank herbert".lowercase(),
        cachedAt = 0,
        addedAt = addedAt,
    )

    @Before fun fill() =
        runBlocking {
            db.library().upsertWorks(
                listOf(
                    work(1, "Dune", series = 5, index = 1.0),
                    work(2, "Messiah", series = 5, index = 2.0),
                    work(3, "Emma", kinds = ",epub,"),
                    work(4, "Hidden one", addedAt = 100),
                ),
            )
            db.personal().upsertHidden(HiddenWorkEntity(1, 4, 1, 1, false))
            db.library().upsertItems(listOf(ItemEntity(1, 20, 2, 1, "audio", 3, false, 0, null, null)))
            db.downloads().upsert(DownloadEntity(1, 7, 20, 2, "audio", "Messiah", null, null, "complete", 1, 1, 0, null, 1, 1))
            db.phone().insert(PhoneBookEntity(3, "audio", "Mine", "Me", 1, "x", 1))
            Unit
        }

    @After fun close() = db.close()

    private fun titles(books: List<CarBook>) = books.map { it.title }

    @Test fun `only audiobooks that may be seen, newest first, with the server there`() =
        runBlocking {
            assertEquals(listOf("Messiah", "Dune"), titles(library.recent()))
            assertEquals(listOf("Dune Chronicles"), library.series().map { it.name })
            assertEquals(listOf("Dune", "Messiah"), titles(library.seriesBooks(5)))
            assertEquals(listOf("Dune"), titles(library.search("herbert dune")).filter { it == "Dune" })
            assertEquals(emptyList<String>(), titles(library.search("hidden")))
            assertEquals(listOf("Messiah", "Mine"), titles(library.onPhone()))
        }

    @Test fun `a search of very many words is a search`() =
        runBlocking {
            val words = (1..1_200).joinToString(" ") { "word$it" }
            assertEquals(emptyList<String>(), titles(library.search(words)))
            assertEquals(listOf("Dune"), titles(library.search("dune ".repeat(1_200))).filter { it == "Dune" })
        }

    @Test fun `without the server only what is on the phone`() =
        runBlocking {
            online = false
            assertEquals(listOf("Messiah"), titles(library.recent()))
            assertEquals(listOf("Messiah"), titles(library.seriesBooks(5)))
            assertEquals(20L, library.itemOf(CarIds.Book(workId = 2)))
            assertEquals(null, library.itemOf(CarIds.Book(workId = 1)))
        }

    @Test fun `a book of several files has chapters to list, and is played by its downloaded item`() =
        runBlocking {
            val messiah = library.recent().first()
            assertEquals(CarIds.Book(itemId = 20), messiah.book)
        }

    @Test fun `reading now is what was started, the latest first, the phone's books among them`() =
        runBlocking {
            db.personal().upsertProgress(ProgressEntity(1, 20, "{}", 30.0, 10.0, 100, 100, null))
            db.personal().upsertProgress(ProgressEntity(0, -3, "{}", 30.0, 10.0, 200, 0, null))
            assertEquals(listOf("Mine", "Messiah"), titles(library.reading()))
        }

    private fun <T> await(future: com.google.common.util.concurrent.ListenableFuture<T>): T {
        val end = System.currentTimeMillis() + 10_000
        while (!future.isDone) {
            check(System.currentTimeMillis() < end) { "no answer" }
            shadowOf(Looper.getMainLooper()).idle()
            Thread.sleep(10)
        }
        return future.get()
    }

    @Test fun `only the app and the car browse, and signed out the tree says to sign in`() {
        var signedIn = true
        val player = ExoPlayer.Builder(context).build()
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
        val manager =
            PlaybackManager(
                context = context,
                appScope = scope,
                sessionProvider = { null },
                httpClient = okhttp3.OkHttpClient(),
                prefsStore =
                    PlayerPrefsStore(
                        androidx.datastore.preferences.core.PreferenceDataStoreFactory.create {
                            File(context.cacheDir, "car.preferences_pb")
                        },
                    ),
                listeningOutbox = ListeningOutbox(
                    app.moreader.data.outbox
                        .Outbox(db.outbox()),
                ),
                onUnauthorized = {},
            )
        val gate = LibraryGate(context, context.packageName, scope, { library.takeIf { signedIn } }, manager)
        val session = MediaLibrarySession.Builder(context, player, gate).setId("car-test").build()
        try {
            val car = controller("com.google.android.projection.gearhead")
            val other = controller("com.example.other")
            assertNotEquals(SessionResult.RESULT_SUCCESS, await(gate.onGetLibraryRoot(session, other, null)).resultCode)
            assertNotEquals(SessionResult.RESULT_SUCCESS, await(gate.onGetChildren(session, other, CarIds.RECENT, 0, 10, null)).resultCode)
            val recent = await(gate.onGetChildren(session, car, CarIds.RECENT, 0, 10, null)).value!!
            assertEquals(listOf("Messiah", "Dune"), recent.map { it.mediaMetadata.title.toString() })
            assertEquals(
                "content://${context.packageName}.covers/w2",
                recent
                    .first()
                    .mediaMetadata.artworkUri
                    .toString(),
            )
            signedIn = false
            val out = await(gate.onGetChildren(session, car, CarIds.ROOT, 0, 10, null)).value!!
            assertEquals(listOf(context.getString(R.string.car_signed_out)), out.map { it.mediaMetadata.title.toString() })
            assertEquals(false, out.single().mediaMetadata.isPlayable)
        } finally {
            session.release()
            player.release()
        }
    }

    private fun controller(name: String) =
        MediaSession.ControllerInfo.createTestOnlyControllerInfo(name, 1, 1, 1, 1, false, android.os.Bundle.EMPTY, true)
}
