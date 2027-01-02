package app.moreader.audio

import android.app.Notification
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Bundle
import android.util.Log
import androidx.annotation.OptIn
import androidx.core.app.NotificationChannelCompat
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.app.ServiceCompat
import androidx.media3.common.C
import androidx.media3.common.ForwardingPlayer
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.session.CommandButton
import androidx.media3.session.DefaultMediaNotificationProvider
import androidx.media3.session.LibraryResult
import androidx.media3.session.MediaButtonReceiver
import androidx.media3.session.MediaLibraryService
import androidx.media3.session.MediaSession
import androidx.media3.session.SessionError
import app.moreader.MainActivity
import app.moreader.MoreaderApplication
import app.moreader.R
import app.moreader.data.api.MoreaderApi
import app.moreader.data.library.LibraryFilter
import app.moreader.data.model.ItemKind
import app.moreader.i18n.AppLocales
import com.google.common.collect.ImmutableList
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import com.google.common.util.concurrent.SettableFuture
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

/**
 * Keeps the audiobook playing in the background and shows it on the lock screen, in the
 * notification, to Bluetooth and headset buttons and in Android Auto, through a Media3 library session.
 *
 * The player itself belongs to [PlaybackManager] (so the app UI and the session control the same
 * player); this service only wraps it. What the car lists comes from [CarLibrary]; what it chooses goes to the manager,
 * never straight into the player, which only ever holds the one book the manager loaded.
 */
@OptIn(UnstableApi::class)
class PlaybackService : MediaLibraryService() {
    private var session: MediaLibrarySession? = null
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private var book: Pair<ExoPlayer, Player>? = null

    /** Runs while the service is in the foreground for a book that is not there yet ([onStartCommand]). */
    private var holding: Job? = null

    private val container get() = (application as MoreaderApplication).container

    /** The audiobook as the session sees it (one wrapper per ExoPlayer: closing the player makes a new one). */
    private fun bookPlayer(manager: PlaybackManager): Player {
        val exo = manager.player()
        return book?.takeIf { it.first === exo }?.second ?: BookPlayer(exo, manager).also { book = exo to it }
    }

    override fun attachBaseContext(newBase: Context) = super.attachBaseContext(AppLocales.wrap(newBase))

    override fun onCreate() {
        super.onCreate()
        val manager = container.playback
        val router = container.sessionRouter
        // Reading aloud may be what started the service: then no audiobook player is made.
        val player = router.speech.value ?: bookPlayer(manager)
        session =
            MediaLibrarySession
                .Builder(this, player, LibraryGate(this, packageName, scope, ::carLibrary, manager, ::takeBackFromSpeech))
                .setId("moreader-audiobook")
                .setSessionActivity(openApp())
                .setBitmapLoader(manager.bitmapLoader())
                .setMediaButtonPreferences(buttons(PlayerChoices.DEFAULT_BACK, PlayerChoices.DEFAULT_FORWARD))
                .build()
        setMediaNotificationProvider(
            DefaultMediaNotificationProvider
                .Builder(this)
                .setChannelId(CHANNEL)
                .setChannelName(R.string.notification_channel_playback)
                .build(),
        )
        // The app drives the players itself and no controller of its own connects, so the session is handed to the
        // service here: without this Media3 shows no notification and never moves to the foreground.
        session?.let(::addSession)
        scope.launch {
            router.speech.collect { speech ->
                val current = session ?: return@collect
                // Only a loaded audiobook gets a player made for it.
                val next =
                    speech ?: if (manager.state.value.itemId != null) bookPlayer(manager) else return@collect
                if (current.player !== next) current.player = next
            }
        }
        // The app closed the player while the car stays connected: the session gets a fresh, empty one. A moment later,
        // because closing usually ends the service.
        scope.launch {
            manager.playerNow.collect { exo ->
                val current = session ?: return@collect
                if (exo == null) {
                    if (book == null) return@collect
                    delay(REPLACE_AFTER_MS)
                }
                if (router.speech.value == null) {
                    val next = bookPlayer(manager)
                    if (current.player !== next) current.player = next
                }
            }
        }
        scope.launch {
            container.playerPrefs.flow
                .map { it.skipBackS to it.skipForwardS }
                .distinctUntilChanged()
                .collect { (back, forward) -> session?.setMediaButtonPreferences(buttons(back, forward)) }
        }
        // Signing in or out changes what the car may list.
        scope.launch {
            container.sessions.state
                .map { container.currentAccount()?.session?.generation }
                .distinctUntilChanged()
                .drop(1)
                .collect {
                    val current = session ?: return@collect
                    for (parent in listOf(CarIds.ROOT, CarIds.READING, CarIds.RECENT, CarIds.SERIES, CarIds.PHONE)) {
                        current.notifyChildrenChanged(parent, Int.MAX_VALUE, null)
                    }
                }
        }
    }

    private fun openApp(): PendingIntent =
        PendingIntent.getActivity(
            this,
            0,
            Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )

    /**
     * "Play" on a headset while the app is closed starts this service as one of the foreground ([ResumeButtonReceiver]), and
     * Android ends the app when no notification follows within seconds. Media3 shows one only once there is something to
     * play: a book that loads slowly did that, and one that cannot be had (the server away, the book gone) always. So there is
     * one at once, which Media3's replaces.
     */
    override fun onStartCommand(
        intent: Intent?,
        flags: Int,
        startId: Int,
    ): Int {
        if (intent?.action == Intent.ACTION_MEDIA_BUTTON) holdForeground()
        return super.onStartCommand(intent, flags, startId)
    }

    private fun holdForeground() {
        val state = container.playback.state
        // A book that is there is Media3's to show.
        if (holding?.isActive == true || state.value.status == PlayerStatus.Ready || container.sessionRouter.speaking) return
        try {
            val type = ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK
            ServiceCompat.startForeground(this, DefaultMediaNotificationProvider.DEFAULT_NOTIFICATION_ID, onItsWay(), type)
        } catch (e: IllegalStateException) {
            // Not started as one of the foreground, but from the background: nobody waits for a notification.
            Log.w(TAG, "the service may not go to the foreground", e)
            return
        }
        holding =
            scope.launch {
                withTimeoutOrNull(CHOOSE_MS) { state.first { it.status == PlayerStatus.Loading || it.status == PlayerStatus.Ready } }
                val loaded = withTimeoutOrNull(LOAD_MS) { state.first { it.status != PlayerStatus.Loading } } ?: state.value
                if (loaded.status == PlayerStatus.Ready) return@launch
                ServiceCompat.stopForeground(this@PlaybackService, ServiceCompat.STOP_FOREGROUND_REMOVE)
                stopSelf()
            }
    }

    private fun onItsWay(): Notification {
        val channel =
            NotificationChannelCompat
                .Builder(CHANNEL, NotificationManagerCompat.IMPORTANCE_LOW)
                .setName(getString(R.string.notification_channel_playback))
                .build()
        NotificationManagerCompat.from(this).createNotificationChannel(channel)
        return NotificationCompat
            .Builder(this, CHANNEL)
            .setSmallIcon(android.R.drawable.ic_media_play)
            .setContentTitle(getString(R.string.app_name))
            .setContentText(getString(R.string.player_loading))
            .setContentIntent(openApp())
            .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
            .setSilent(true)
            .build()
    }

    /** A book is chosen while the voice has the session: reading aloud ends, and the session shows the audiobook again. */
    private fun takeBackFromSpeech() {
        if (!container.sessionRouter.speaking) return
        container.readAloud.stop()
        session?.player = bookPlayer(container.playback)
    }

    /** Skip back and forward next to play/pause, with the seconds that were chosen. */
    private fun buttons(
        backS: Int,
        forwardS: Int,
    ): List<CommandButton> =
        listOf(
            CommandButton
                .Builder(SkipIcons.back(backS))
                .setPlayerCommand(Player.COMMAND_SEEK_BACK)
                .setDisplayName(getString(R.string.player_skip_back, backS))
                .setSlots(CommandButton.SLOT_BACK)
                .build(),
            CommandButton
                .Builder(SkipIcons.forward(forwardS))
                .setPlayerCommand(Player.COMMAND_SEEK_FORWARD)
                .setDisplayName(getString(R.string.player_skip_forward, forwardS))
                .setSlots(CommandButton.SLOT_FORWARD)
                .build(),
        )

    /** The account's car library, or null when signed out. Waits for the stored login at a cold start. */
    private suspend fun carLibrary(): CarLibrary? {
        val account = container.awaitAccount() ?: return null
        val repository = container.libraryRepository(account.session)
        return CarLibrary(
            db = account.db,
            serverId = account.session.serverId,
            userId = account.session.user.id,
            downloads = account.local,
            online = { container.reachability.online.value },
            refresh = { query ->
                quietly {
                    refreshAudiobooks(account.api, query) {
                        account.db.library().upsertWorks(
                            it.map { dto ->
                                account.mappers.toEntity(dto, System.currentTimeMillis())
                            },
                        )
                    }
                }
            },
            lookUp = { workId ->
                quietly { repository.refreshWork(workId) }?.firstOrNull { it.kind == ItemKind.Audio && !it.missing }?.id
            },
            chaptersOf = { itemId ->
                quietly { account.api.chapters(itemId) }
                    .orEmpty()
                    .mapNotNull { c -> c.startS?.let { Chapter(c.title, it) } }
                    .sortedBy { it.startS }
            },
        )
    }

    private suspend fun refreshAudiobooks(
        api: MoreaderApi,
        query: String?,
        store: suspend (List<app.moreader.data.api.WorkSummaryDto>) -> Unit,
    ) {
        val filter = LibraryFilter(formats = setOf(ItemKind.Audio)).serverFilter()
        val page = api.listWorks(REFRESH, 0, query, filter, false, if (query == null) "added" else null)
        store(page.items)
    }

    /** The server's answer if it comes soon: the car must not wait for a slow line. */
    private suspend fun <T : Any> quietly(block: suspend () -> T): T? =
        try {
            withTimeoutOrNull(ASK_MS) { block() }
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            Log.w(TAG, "the server did not answer the car", e)
            null
        }

    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo): MediaLibrarySession? = session

    override fun onTaskRemoved(rootIntent: Intent?) {
        // Swiped away from the recents while paused: nothing left to show. While playing it keeps going.
        if (!isPlaybackOngoing) pauseAllPlayersAndStopSelf()
    }

    override fun onDestroy() {
        // The players outlive the service (their owners release them); only the session goes.
        scope.cancel()
        session?.release()
        session = null
        super.onDestroy()
    }

    private companion object {
        const val TAG = "PlaybackService"
        const val CHANNEL = "moreader-playback"
        const val REPLACE_AFTER_MS = 500L

        /** From the button to the book being looked for: the stored login is read first. */
        const val CHOOSE_MS = 15_000L

        /** Longer than any of the questions asked for a book may take. */
        const val LOAD_MS = 60_000L
        const val ASK_MS = 3_000L
        const val REFRESH = 50
    }
}

/** A media button while the app is not running: the service starts only when there is a book to resume. */
@OptIn(UnstableApi::class)
class ResumeButtonReceiver : MediaButtonReceiver() {
    override fun shouldStartForegroundService(
        context: Context,
        intent: Intent,
    ): Boolean = (context.applicationContext as MoreaderApplication).container.resumeStore.itemId != null
}

/** Media3 has icons for some lengths of a skip; for the others a plain one. */
@OptIn(UnstableApi::class)
internal object SkipIcons {
    fun back(seconds: Int) =
        when (seconds) {
            5 -> CommandButton.ICON_SKIP_BACK_5
            10 -> CommandButton.ICON_SKIP_BACK_10
            15 -> CommandButton.ICON_SKIP_BACK_15
            30 -> CommandButton.ICON_SKIP_BACK_30
            else -> CommandButton.ICON_SKIP_BACK
        }

    fun forward(seconds: Int) =
        when (seconds) {
            5 -> CommandButton.ICON_SKIP_FORWARD_5
            10 -> CommandButton.ICON_SKIP_FORWARD_10
            15 -> CommandButton.ICON_SKIP_FORWARD_15
            30 -> CommandButton.ICON_SKIP_FORWARD_30
            else -> CommandButton.ICON_SKIP_FORWARD
        }
}

/**
 * Decides who may connect to the session ([ControllerPolicy]), who may browse and choose (the app and Android Auto), and
 * turns what is chosen into a book of the manager's.
 */
@OptIn(UnstableApi::class)
internal class LibraryGate(
    private val context: Context,
    private val ownPackage: String,
    private val scope: CoroutineScope,
    private val library: suspend () -> CarLibrary?,
    private val manager: PlaybackManager,
    /** Run before a chosen book goes to the player. */
    private val beforeChoosing: () -> Unit = {},
) : MediaLibraryService.MediaLibrarySession.Callback {
    private fun mayChoose(controller: MediaSession.ControllerInfo) =
        ControllerPolicy.mayChangeMedia(controller.packageName, ownPackage, controller.isPackageNameVerified)

    private fun <T : Any> future(block: suspend () -> T): ListenableFuture<T> {
        val result = SettableFuture.create<T>()
        scope.launch {
            try {
                result.set(block())
            } catch (e: CancellationException) {
                result.cancel(false)
                throw e
            } catch (e: Exception) {
                result.setException(e)
            }
        }
        return result
    }

    private fun <T : Any> denied(): ListenableFuture<LibraryResult<T>> =
        Futures.immediateFuture(LibraryResult.ofError(SessionError.ERROR_PERMISSION_DENIED))

    override fun onConnect(
        session: MediaSession,
        controller: MediaSession.ControllerInfo,
    ): MediaSession.ConnectionResult {
        if (!ControllerPolicy.mayConnect(controller.packageName, ownPackage, controller.isTrusted, controller.isPackageNameVerified)) {
            return MediaSession.ConnectionResult.reject()
        }
        val player =
            if (mayChoose(controller)) {
                MediaSession.ConnectionResult.DEFAULT_PLAYER_COMMANDS
            } else {
                MediaSession.ConnectionResult.DEFAULT_PLAYER_COMMANDS
                    .buildUpon()
                    .removeAll(Player.COMMAND_SET_MEDIA_ITEM, Player.COMMAND_CHANGE_MEDIA_ITEMS)
                    .build()
            }
        return MediaSession.ConnectionResult
            .AcceptedResultBuilder(session)
            .setAvailableSessionCommands(MediaSession.ConnectionResult.DEFAULT_SESSION_AND_LIBRARY_COMMANDS)
            .setAvailablePlayerCommands(player)
            .build()
    }

    override fun onGetLibraryRoot(
        session: MediaLibraryService.MediaLibrarySession,
        browser: MediaSession.ControllerInfo,
        params: MediaLibraryService.LibraryParams?,
    ): ListenableFuture<LibraryResult<MediaItem>> {
        if (!mayChoose(browser) && params?.isRecent != true) return denied()
        return Futures.immediateFuture(LibraryResult.ofItem(folder(CarIds.ROOT, context.getString(R.string.app_name)), params))
    }

    override fun onGetChildren(
        session: MediaLibraryService.MediaLibrarySession,
        browser: MediaSession.ControllerInfo,
        parentId: String,
        page: Int,
        pageSize: Int,
        params: MediaLibraryService.LibraryParams?,
    ): ListenableFuture<LibraryResult<ImmutableList<MediaItem>>> {
        if (!mayChoose(browser)) return denied()
        return future { LibraryResult.ofItemList(ImmutableList.copyOf(paged(children(parentId), page, pageSize)), params) }
    }

    override fun onGetItem(
        session: MediaLibraryService.MediaLibrarySession,
        browser: MediaSession.ControllerInfo,
        mediaId: String,
    ): ListenableFuture<LibraryResult<MediaItem>> {
        if (!mayChoose(browser)) return denied()
        return future {
            val play = CarIds.parsePlay(mediaId)
            val library = library()
            val found = play?.book?.let { b -> library?.itemOf(b)?.let { library.describe(it) } }
            if (found != null) {
                LibraryResult.ofItem(item(found), null)
            } else {
                LibraryResult.ofError(SessionError.ERROR_BAD_VALUE)
            }
        }
    }

    override fun onSearch(
        session: MediaLibraryService.MediaLibrarySession,
        browser: MediaSession.ControllerInfo,
        query: String,
        params: MediaLibraryService.LibraryParams?,
    ): ListenableFuture<LibraryResult<Void>> {
        if (!mayChoose(browser)) return denied()
        scope.launch {
            val found =
                try {
                    library()?.search(query).orEmpty().size
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    Log.w("LibraryGate", "the search failed", e)
                    0
                }
            session.notifySearchResultChanged(browser, query, found, params)
        }
        return Futures.immediateFuture(LibraryResult.ofVoid())
    }

    override fun onGetSearchResult(
        session: MediaLibraryService.MediaLibrarySession,
        browser: MediaSession.ControllerInfo,
        query: String,
        page: Int,
        pageSize: Int,
        params: MediaLibraryService.LibraryParams?,
    ): ListenableFuture<LibraryResult<ImmutableList<MediaItem>>> {
        if (!mayChoose(browser)) return denied()
        return future {
            val items = library()?.search(query).orEmpty().map(::item)
            LibraryResult.ofItemList(ImmutableList.copyOf(paged(items, page, pageSize)), params)
        }
    }

    override fun onAddMediaItems(
        mediaSession: MediaSession,
        controller: MediaSession.ControllerInfo,
        mediaItems: List<MediaItem>,
    ): ListenableFuture<List<MediaItem>> =
        if (mayChoose(controller)) {
            future { listOf(chosen(mediaItems.firstOrNull())) }
        } else {
            Futures.immediateFailedFuture(UnsupportedOperationException("only moreader and the car choose what plays"))
        }

    override fun onSetMediaItems(
        mediaSession: MediaSession,
        controller: MediaSession.ControllerInfo,
        mediaItems: List<MediaItem>,
        startIndex: Int,
        startPositionMs: Long,
    ): ListenableFuture<MediaSession.MediaItemsWithStartPosition> =
        if (mayChoose(controller)) {
            // Where it starts is the manager's to say: a position from outside may be old.
            future { MediaSession.MediaItemsWithStartPosition(listOf(chosen(mediaItems.firstOrNull())), 0, C.TIME_UNSET) }
        } else {
            Futures.immediateFailedFuture(UnsupportedOperationException("only moreader and the car choose what plays"))
        }

    override fun onPlaybackResumption(
        mediaSession: MediaSession,
        controller: MediaSession.ControllerInfo,
        isForPlayback: Boolean,
    ): ListenableFuture<MediaSession.MediaItemsWithStartPosition> =
        future {
            val library = library() ?: error("signed out")
            val itemId = manager.resumeItemId ?: error("nothing was listened to")
            val found = library.describe(itemId)
            val item = found?.let(::item) ?: MediaItem.Builder().setMediaId(CarIds.play(CarIds.Book(itemId = itemId))).build()
            MediaSession.MediaItemsWithStartPosition(listOf(item), 0, C.TIME_UNSET)
        }

    /** The book a controller asked for: by its media id, or by what was said. */
    private suspend fun chosen(asked: MediaItem?): MediaItem {
        val library = library() ?: error("signed out")
        val id = asked?.mediaId.orEmpty()
        val query = asked?.requestMetadata?.searchQuery
        val play = CarIds.parsePlay(id)
        val itemId =
            when {
                play != null -> library.itemOf(play.book)

                !query.isNullOrBlank() -> library.search(query).firstOrNull()?.let { library.itemOf(it.book) }

                // "Play moreader": the last book.
                else -> manager.resumeItemId ?: library.reading().firstOrNull()?.let { library.itemOf(it.book) }
            } ?: error("no such book")
        beforeChoosing()
        return MediaItem
            .Builder()
            .setMediaId(CarIds.play(CarIds.Book(itemId = itemId), play?.chapter))
            .build()
    }

    private suspend fun children(parentId: String): List<MediaItem> {
        val library = library() ?: return listOf(message(context.getString(R.string.car_signed_out)))
        val items =
            when {
                parentId == CarIds.ROOT -> {
                    return listOf(
                        folder(CarIds.READING, context.getString(R.string.car_reading)),
                        folder(CarIds.RECENT, context.getString(R.string.car_recent)),
                        folder(CarIds.SERIES, context.getString(R.string.car_series)),
                        folder(CarIds.PHONE, context.getString(R.string.car_phone)),
                    )
                }

                parentId == CarIds.READING -> {
                    library.reading().map(::item)
                }

                parentId == CarIds.RECENT -> {
                    library.recent().map(::item)
                }

                parentId == CarIds.PHONE -> {
                    library.onPhone().map(::item)
                }

                parentId == CarIds.SERIES -> {
                    library.series().map {
                        folder(CarIds.seriesFolder(it.id), it.name, cover(it.coverKey))
                    }
                }

                parentId.startsWith("series/") -> {
                    parentId
                        .removePrefix("series/")
                        .toLongOrNull()
                        ?.let { library.seriesBooks(it).map(::item) }
                        .orEmpty()
                }

                parentId.startsWith("book/") -> {
                    chapters(library, parentId.removePrefix("book/"))
                }

                else -> {
                    emptyList()
                }
            }
        return items.ifEmpty { listOf(message(context.getString(R.string.car_empty))) }
    }

    private suspend fun chapters(
        library: CarLibrary,
        key: String,
    ): List<MediaItem> {
        val book = CarIds.parseBook(key) ?: return emptyList()
        val itemId = library.itemOf(book) ?: return emptyList()
        val resume = playable(CarIds.play(book), context.getString(R.string.car_resume), "", null)
        return listOf(resume) +
            library.chapters(itemId).mapIndexed { index, chapter -> playable(CarIds.play(book, index), chapter.title, "", null) }
    }

    private fun item(found: CarBook): MediaItem {
        val art = cover(found.coverKey)
        return if (found.hasChapters) {
            folder(CarIds.folder(found.book), found.title, art, found.author, MediaMetadata.MEDIA_TYPE_AUDIO_BOOK)
        } else {
            playable(CarIds.play(found.book), found.title, found.author, art)
        }
    }

    private fun cover(key: String) = CarCovers.uri(context, key).also { CarCovers.grant(context, key) }

    private fun playable(
        id: String,
        title: String,
        artist: String,
        art: android.net.Uri?,
    ) = MediaItem
        .Builder()
        .setMediaId(id)
        .setMediaMetadata(
            MediaMetadata
                .Builder()
                .setTitle(title)
                .setArtist(artist.ifEmpty { null })
                .setArtworkUri(art)
                .setIsPlayable(true)
                .setIsBrowsable(false)
                .setMediaType(MediaMetadata.MEDIA_TYPE_AUDIO_BOOK_CHAPTER)
                .build(),
        ).build()

    private fun folder(
        id: String,
        title: String,
        art: android.net.Uri? = null,
        artist: String = "",
        type: Int = MediaMetadata.MEDIA_TYPE_FOLDER_MIXED,
    ) = MediaItem
        .Builder()
        .setMediaId(id)
        .setMediaMetadata(
            MediaMetadata
                .Builder()
                .setTitle(title)
                .setArtist(artist.ifEmpty { null })
                .setArtworkUri(art)
                .setIsPlayable(false)
                .setIsBrowsable(true)
                .setMediaType(type)
                .build(),
        ).build()

    /** A line that can be neither played nor opened. */
    private fun message(text: String) =
        MediaItem
            .Builder()
            .setMediaId(CarIds.MESSAGE)
            .setMediaMetadata(
                MediaMetadata
                    .Builder()
                    .setTitle(text)
                    .setIsPlayable(false)
                    .setIsBrowsable(false)
                    .build(),
            ).build()

    private fun paged(
        items: List<MediaItem>,
        page: Int,
        pageSize: Int,
    ): List<MediaItem> {
        val from = (page.toLong() * pageSize).coerceIn(0, items.size.toLong()).toInt()
        return items.subList(from, (from.toLong() + pageSize).coerceAtMost(items.size.toLong()).toInt())
    }
}

/**
 * What the session and its controllers see of the player: the whole book as one item. "Next" and "previous" (headset,
 * car, notification) skip the chosen seconds, or change chapter when the listener chose so, and a book chosen from
 * outside is opened by the manager instead of being put into the player.
 */
@OptIn(UnstableApi::class)
internal class BookPlayer(
    player: Player,
    private val manager: PlaybackManager,
) : ForwardingPlayer(player) {
    override fun getAvailableCommands(): Player.Commands =
        super
            .getAvailableCommands()
            .buildUpon()
            .addAll(
                Player.COMMAND_SEEK_TO_NEXT,
                Player.COMMAND_SEEK_TO_PREVIOUS,
                Player.COMMAND_SEEK_BACK,
                Player.COMMAND_SEEK_FORWARD,
            ).build()

    override fun isCommandAvailable(command: Int): Boolean = availableCommands.contains(command)

    // A "play" while the player already means to play changes nothing in it, but is still the listener asking.
    override fun play() {
        if (manager.state.value.status == PlayerStatus.Loading) {
            manager.wantPlay()
            return
        }
        manager.playFromOutside()
        super.play()
        manager.playPressed()
    }

    override fun setPlayWhenReady(playWhenReady: Boolean) {
        if (playWhenReady) play() else super.setPlayWhenReady(false)
    }

    // While the manager loads, there is nothing to prepare.
    override fun prepare() {
        if (manager.state.value.status != PlayerStatus.Loading) super.prepare()
    }

    override fun setMediaItem(mediaItem: MediaItem) = choose(mediaItem)

    override fun setMediaItem(
        mediaItem: MediaItem,
        startPositionMs: Long,
    ) = choose(mediaItem)

    override fun setMediaItem(
        mediaItem: MediaItem,
        resetPosition: Boolean,
    ) = choose(mediaItem)

    override fun setMediaItems(mediaItems: List<MediaItem>) = choose(mediaItems.firstOrNull())

    override fun setMediaItems(
        mediaItems: List<MediaItem>,
        resetPosition: Boolean,
    ) = choose(mediaItems.firstOrNull())

    override fun setMediaItems(
        mediaItems: List<MediaItem>,
        startIndex: Int,
        startPositionMs: Long,
    ) = choose(mediaItems.getOrNull(startIndex) ?: mediaItems.firstOrNull())

    private fun choose(item: MediaItem?) {
        val play = item?.let { CarIds.parsePlay(it.mediaId) } ?: return
        manager.openFromOutside(play.book.itemId ?: return, play.chapter)
    }

    // The system's seek bar is the listener moving by hand, like the scrubber in the app.
    override fun seekTo(positionMs: Long) {
        if (positionMs == C.TIME_UNSET) super.seekTo(positionMs) else manager.seekTo(positionMs / 1000.0)
    }

    override fun seekTo(
        mediaItemIndex: Int,
        positionMs: Long,
    ) {
        if (positionMs == C.TIME_UNSET) super.seekTo(mediaItemIndex, positionMs) else manager.seekTo(positionMs / 1000.0)
    }

    override fun seekToNext() = if (manager.state.value.chapterButtons) manager.nextChapter() else manager.skipForward()

    override fun seekToNextMediaItem() = seekToNext()

    override fun seekToPrevious() = if (manager.state.value.chapterButtons) manager.previousChapter() else manager.skipBack()

    override fun seekToPreviousMediaItem() = seekToPrevious()

    override fun seekBack() = manager.skipBack()

    override fun seekForward() = manager.skipForward()

    override fun getSeekBackIncrement(): Long = manager.skipBackMs()

    override fun getSeekForwardIncrement(): Long = manager.skipForwardMs()
}
