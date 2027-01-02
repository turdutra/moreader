package app.moreader.support

import android.content.Context
import androidx.datastore.preferences.core.PreferenceDataStoreFactory
import androidx.room.withTransaction
import androidx.test.core.app.ApplicationProvider
import app.moreader.AccountServices
import app.moreader.ahead.ContinueAhead
import app.moreader.data.account.AccountSettingsRepository
import app.moreader.data.account.AccountSettingsStore
import app.moreader.data.account.DeviceSettings
import app.moreader.data.api.ApiJson
import app.moreader.data.api.MoreaderApi
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.download.DownloadManager
import app.moreader.data.download.DownloadScheduler
import app.moreader.data.download.DownloadSettings
import app.moreader.data.download.FileFetcher
import app.moreader.data.download.FinishedDownloads
import app.moreader.data.download.OpenBooks
import app.moreader.data.export.AnnotationExporter
import app.moreader.data.fonts.FontRepository
import app.moreader.data.journal.ClippingRepository
import app.moreader.data.journal.JournalRepository
import app.moreader.data.library.AccountLibraryFilters
import app.moreader.data.model.Role
import app.moreader.data.model.UserInfo
import app.moreader.data.net.AuthState
import app.moreader.data.net.HttpTimeouts
import app.moreader.data.net.Reachability
import app.moreader.data.outbox.Outbox
import app.moreader.data.outbox.OutboxHandler
import app.moreader.data.outbox.OutboxTarget
import app.moreader.data.phone.DownloadKeeper
import app.moreader.data.phone.LocalBooks
import app.moreader.data.phone.Media3AudioTags
import app.moreader.data.phone.PhoneBooks
import app.moreader.data.reading.ReadingOutbox
import app.moreader.data.repo.ActiveSession
import app.moreader.data.repo.BookCache
import app.moreader.data.repo.Mappers
import app.moreader.data.sync.AnnotationRepository
import app.moreader.data.sync.BookmarkRepository
import app.moreader.data.sync.FolderRepository
import app.moreader.data.sync.HiddenRepository
import app.moreader.data.sync.LibraryVisibilityRepository
import app.moreader.data.sync.LostChanges
import app.moreader.data.sync.OutboxHandlers
import app.moreader.data.sync.PositionRule
import app.moreader.data.sync.ProgressStore
import app.moreader.data.sync.ShelfRepository
import app.moreader.data.sync.SyncRepository
import app.moreader.data.sync.SyncWriter
import app.moreader.data.words.WordRepository
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import java.io.File

/** A scheduler that only remembers what it was asked. */
class RecordingScheduler : DownloadScheduler {
    val scheduled = mutableListOf<Triple<Long, Long, Long>>()
    val expedited = mutableListOf<Boolean>()

    /** Items whose job is gone. */
    val lost = mutableSetOf<Long>()
    val cancelled = mutableListOf<Long>()
    var cancelledAll = false

    /** Whether a request for several items may become one user-initiated job. */
    var takesBatches = false
    val batches = mutableListOf<Long>()
    val pendingBatches = mutableSetOf<Long>()
    val cancelledBatches = mutableListOf<Long>()

    override fun scheduleBatch(
        serverId: Long,
        userId: Long,
        batchId: Long,
        bytes: Long,
    ): Boolean {
        onScheduleBatch()
        if (!takesBatches) return false
        batches += batchId
        pendingBatches += batchId
        return true
    }

    override fun isBatchScheduled(batchId: Long) = batchId in pendingBatches

    override fun cancelBatch(batchId: Long) {
        cancelledBatches += batchId
        pendingBatches -= batchId
    }

    /** Runs inside each call: a test cancels its caller there, between two writes of the manager. */
    var onSchedule: () -> Unit = {}
    var onScheduleBatch: () -> Unit = {}
    var onCancel: () -> Unit = {}

    override fun schedule(
        serverId: Long,
        userId: Long,
        itemId: Long,
        expedited: Boolean,
    ) {
        onSchedule()
        scheduled += Triple(serverId, userId, itemId)
        this.expedited += expedited
    }

    override suspend fun isScheduled(
        serverId: Long,
        userId: Long,
        itemId: Long,
    ) = itemId !in lost

    override fun cancel(
        serverId: Long,
        userId: Long,
        itemId: Long,
    ) {
        onCancel()
        cancelled += itemId
    }

    override fun cancelAll() {
        cancelledAll = true
    }
}

/**
 * The offline services of one login over an in-memory Room, a scripted server and a temporary `filesDir`: what
 * `AppContainer.account()` builds, wired by hand so tests can look inside.
 */
class AccountFixture(
    val fake: FakeServer,
    val filesDir: File,
    val serverId: Long = 1,
    val userId: Long = 7,
    var settings: DownloadSettings = DownloadSettings(),
    var usableSpace: Long = Long.MAX_VALUE / 2,
    val reachability: Reachability? = null,
    timeouts: HttpTimeouts = HttpTimeouts(),
) {
    val context: Context = ApplicationProvider.getApplicationContext()
    val db: MoreaderDatabase = MoreaderDatabase.inMemory(context)
    var restoresHeard = 0
    val http = TestHttp(listOf(fake.baseUrl), timeouts, reachability).also {
        it.auth.credentials =
            AuthState.Credentials(fake.baseUrl, "tok-123")
    }
    val api: MoreaderApi =
        http.api(fake.baseUrl, synced = { db.personal().syncState(serverId, userId)?.changesSince ?: 0 }) { restoresHeard++ }
    var now = 1_000_000L
    var seconds = 1_800_000_000L
    var unauthorized = 0
    val outbox = Outbox(db.outbox(), clock = { now })
    val kicks = mutableListOf<Unit>()
    val writer = SyncWriter(outbox, serverId, userId, transaction = { block -> db.withTransaction { block() } }) { kicks += Unit }
    val scheduler = RecordingScheduler()
    val progress = ProgressStore(api, db.personal(), writer, PositionRule(api, db.journal(), serverId), reachability) { unauthorized++ }
    val openBooks = OpenBooks()
    val hidden = HiddenRepository(db.personal(), writer) { seconds }
    val bookmarks = BookmarkRepository(db.personal(), writer, { seconds }, newId = { "bm-${++ids}" })
    private var ids = 0
    val mappers = Mappers(serverId, api, ApiJson)
    val folders = FolderRepository(db.personal(), db.library(), writer, api, mappers, { seconds }, { now })
    val annotations = AnnotationRepository(db.personal(), writer, { seconds }, newId = { "an-${++ids}" })
    val libraries = LibraryVisibilityRepository(db.visibility(), writer, api)
    val fetcher = FileFetcher(http.client)
    val phone = PhoneBooks(filesDir, db, Media3AudioTags(context), isOpen = openBooks::isOpen, pdfCover = { null })
    val downloads =
        DownloadManager(
            filesDir,
            db,
            api,
            fetcher,
            serverId,
            userId,
            scheduler,
            { settings },
            { unauthorized++ },
            { usableSpace },
            { now },
            openBooks::isOpen,
            deletedCopies = DownloadKeeper(phone, db, serverId, userId, clock = { now }),
            copiesDir = BookCache.dirFor(context.cacheDir, serverId),
        )
    val finished =
        FinishedDownloads(downloads, preference = { settings.afterFinish }, remember = { settings = settings.copy(afterFinish = it) })
    val shelf = ShelfRepository(db.personal(), writer, { seconds }, finished::onFinishedChanged)
    var flushes = 0
    var afterResync = 0
    val journal =
        JournalRepository(db, serverId, api, mappers, writer, File(filesDir, "cache"), flush = { drain() }, clock = { now })
    val clippings = ClippingRepository(db, writer, userId, api, { seconds }, newId = { "clip-${++ids}" })
    var keepWords = true
    val words = WordRepository(db, serverId, api, writer, File(filesDir, "cache"), wanted = { keepWords }, clock = { now })
    val fontsDir = File(filesDir, "fonts")
    val fonts = FontRepository(fontsDir, api, db.journal(), serverId)

    val lost = LostChanges(api, db, writer, clock = { now })
    val sync =
        SyncRepository(
            api,
            db,
            serverId,
            userId,
            flushOutbox = {
                flushes++
                drain().waiting
            },
            afterResync = { afterResync++ },
            onUnauthorized = { unauthorized++ },
            clock = { now },
            lost = lost,
            leaveItemsAfter = downloads::leaveItemsAfter,
            isOpenAfter = { known -> openBooks.open.value.any { it > known } },
        )

    fun handlers(): Map<String, OutboxHandler> =
        OutboxHandlers(
            api,
            db.personal(),
            db.visibility(),
            outbox,
            serverId,
            userId,
            { unauthorized++ },
            { seconds },
            onLibrariesSent = libraries::onSent,
            onFolderCreated = { temporary, real ->
                folders.onCreated(temporary, real)
                lost.onFolderCreated(temporary, real)
            },
            journal = db.journal(),
            transaction = { block -> db.withTransaction { block() } },
        ).all() + (ReadingOutbox.KIND to ReadingOutbox.handler(api))

    /** Sends everything that is due (ignoring the backoff, as when the network comes back). */
    suspend fun drain(ignoreBackoff: Boolean = true) = outbox.drain(OutboxTarget(serverId, userId, handlers()), ignoreBackoff)

    fun session() =
        ActiveSession(serverId, "Test shelf", fake.baseUrl, UserInfo(userId, "arthur", Role.User), "Pixel", signedInAt = 1, generation = 1)

    /**
     * The database stays open, on purpose: what a screen or the app's scope still reads on a background thread would
     * otherwise fail with "connection pool has been closed", in whichever test runs next. It is in memory and goes with
     * the fixture.
     */
    fun close() = Unit
}

/** The same parts as [app.moreader.AccountServices], for tests that run the whole signed-in app. */
fun AccountFixture.services(
    phone: PhoneBooks? = null,
    ahead: ContinueAhead? = null,
): AccountServices =
    run {
        val accountSettings =
            AccountSettingsRepository(
                api = api,
                store =
                    AccountSettingsStore(
                        PreferenceDataStoreFactory.create(scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)) {
                            File.createTempFile("account", ".preferences_pb").also { it.delete() }
                        },
                    ),
                writer = writer,
                device =
                    object : DeviceSettings {
                        override suspend fun language(value: String) = Unit

                        override suspend fun appearance(value: String) = Unit

                        override suspend fun translationTarget(code: String) = Unit
                    },
                waiting = { false },
            )
        AccountServices(
            session = session(),
            api = api,
            db = db,
            writer = writer,
            progress = progress,
            shelf = shelf,
            hidden = hidden,
            folders = folders,
            bookmarks = bookmarks,
            downloads = downloads,
            finished = finished,
            sync = sync,
            lost = lost,
            mappers = mappers,
            annotations = annotations,
            exporter = AnnotationExporter(api, context.cacheDir) { drain() },
            libraries = libraries,
            journal = journal,
            clippings = clippings,
            words = words,
            fonts = fonts,
            phoneBooks = phone,
            localBooks =
                phone?.let {
                    LocalBooks(
                        db,
                        serverId,
                        userId,
                        toModel = { work -> mappers.toModel(work) },
                        coverOf = { null },
                        phoneCoverOf = { id ->
                            it.coverFile(id)?.let { file ->
                                android.net.Uri
                                    .fromFile(file)
                                    .toString()
                            }
                        },
                        booksDir = BookCache.dirFor(context.cacheDir, serverId),
                    )
                },
            settings = accountSettings,
            filters = AccountLibraryFilters(accountSettings, api, db, serverId, libraries, admin = false),
            ahead = ahead,
        )
    }
