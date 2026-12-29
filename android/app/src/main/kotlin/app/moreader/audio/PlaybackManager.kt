package app.moreader.audio

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.util.Log
import androidx.annotation.OptIn
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DataSourceBitmapLoader
import androidx.media3.datasource.DefaultDataSource
import androidx.media3.datasource.HttpDataSource
import androidx.media3.datasource.okhttp.OkHttpDataSource
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.source.ConcatenatingMediaSource2
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.extractor.DefaultExtractorsFactory
import app.moreader.data.api.MoreaderApi
import app.moreader.data.api.ProgressInfoDto
import app.moreader.data.download.LocalDownloads
import app.moreader.data.net.forTransfers
import app.moreader.data.phone.PhoneIds
import app.moreader.data.repo.LoadError
import app.moreader.data.repo.toLoadError
import app.moreader.data.sync.ProgressStore
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.joinAll
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient

/**
 * The signed-in session as playback needs it: the API (with the token), whose rows these are
 * ([serverId], [userId], for the listening outbox) and [generation], which tells one login from the next
 * (a late 401 from an old token must not end the new session).
 */
class PlaybackSession(
    val api: MoreaderApi,
    val serverId: Long,
    val userId: Long,
    val generation: Long,
    /** Positions through Room and the outbox, so a position survives the network being down (phase 7). */
    val progress: ProgressStore? = null,
    /** Audiobooks downloaded for offline listening: played from there. */
    val downloads: LocalDownloads? = null,
)

/**
 * Plays one audiobook at a time and keeps the server informed. It owns the ExoPlayer; the
 * [PlaybackService] wraps that player in a MediaSession (notification, lock screen, Bluetooth and
 * headset buttons) and the UI talks to this class through [PlaybackPort].
 *
 * - **Authenticated streaming:** ExoPlayer reads `/api/v1/files/{id}/content` through an
 *   [OkHttpDataSource] built from the app's one OkHttpClient (derived with [forTransfers]: same
 *   interceptors, so the bearer token and the cleartext guard apply, only the call timeout is off).
 * - **One timeline:** the files are concatenated into a single media item
 *   ([ConcatenatingMediaSource2]) with the durations the server knows, so the position, the duration,
 *   seeking and the system seek bar are all on the whole book, as in the web player.
 * - Position is stored every 15 s while playing, and sent once a minute and at once on pause, end and close
 *   ([ProgressSaver], 409 aware, ADR 0032); listening time goes out in chunks with a client id, through the app-wide persistent
 *   [ListeningOutbox], so a chunk survives going offline, switching books and the process dying.
 *
 * Everything here runs on the main thread, like the player.
 */
@OptIn(UnstableApi::class)
class PlaybackManager(
    private val context: Context,
    private val appScope: CoroutineScope,
    private val sessionProvider: () -> PlaybackSession?,
    httpClient: OkHttpClient,
    private val prefsStore: PlayerPrefsStore,
    private val listeningOutbox: ListeningOutbox,
    /** A request was answered 401: the argument is the [PlaybackSession.generation] that sent it. */
    private val onUnauthorized: (generation: Long) -> Unit,
    private val clock: () -> Long = System::currentTimeMillis,
    /** Reading aloud has the session: closing the audiobook must not stop the service under it. */
    private val keepService: () -> Boolean = { false },
) : PlaybackPort {
    private val main = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private val _state = MutableStateFlow(PlayerUiState())
    override val state: StateFlow<PlayerUiState> = _state.asStateFlow()

    private val httpDataSourceFactory = OkHttpDataSource.Factory(httpClient.forTransfers())

    /**
     * What the player reads from: `file:` URIs (a downloaded book) from the disk, everything else over the app's HTTP
     * client ([DefaultDataSource] hands http(s) to the factory it is given).
     */
    private val dataSourceFactory: DataSource.Factory = DefaultDataSource.Factory(context, httpDataSourceFactory)
    private var exo: ExoPlayer? = null

    private var book: Audiobook? = null
    private var tracker = ListeningTracker()
    private var session: PlaybackSession? = null
    private var saver: ProgressSaver? = null

    /**
     * Set while a moment of the Journal is visited (ADR 0023): nothing about the position is saved, whatever happens
     * to the player (ticks, pause, stop, the end, the service going down), until the listener chooses.
     */
    private var visit: Visit? = null

    /** The book being loaded is loaded for a moment. */
    private var loadingMoment = false

    private class Visit(
        /** Where the listener really is. */
        var returnS: Double,
        /** The end of the moment, where playing stops once. */
        var stopAtS: Double?,
        /**
         * The moment was heard to its end, or the listener moved by hand: the next press of Play means "Continue from
         * here" and ends the visit (also from the headset, the notification or the lock screen).
         */
        var over: Boolean = false,
    )

    private var sleep: SleepTimer? = null
    private var ticker: Job? = null
    private var loadJob: Job? = null
    private var finished = false

    /** The player the session wraps. Created on first use, released by [close]. */
    fun player(): ExoPlayer =
        exo ?: ExoPlayer
            .Builder(context)
            .setMediaSourceFactory(
                DefaultMediaSourceFactory(dataSourceFactory, DefaultExtractorsFactory().setConstantBitrateSeekingEnabled(true)),
            ).setAudioAttributes(
                AudioAttributes
                    .Builder()
                    .setUsage(C.USAGE_MEDIA)
                    .setContentType(C.AUDIO_CONTENT_TYPE_SPEECH)
                    .build(),
                // Audio focus: pause for a call, duck or pause for other apps, resume when it returns.
                true,
            ).setHandleAudioBecomingNoisy(true) // unplugged headphones or a lost Bluetooth link pause playback
            .setWakeMode(C.WAKE_MODE_NETWORK)
            .setSeekBackIncrementMs(PlayerChoices.DEFAULT_BACK * 1000L)
            .setSeekForwardIncrementMs(PlayerChoices.DEFAULT_FORWARD * 1000L)
            .build()
            .also {
                it.addListener(listener)
                exo = it
            }

    /** Loads the cover for the notification and lock screen through the app's client (bearer token included). */
    fun bitmapLoader() = DataSourceBitmapLoader.Builder(context).setDataSourceFactory(dataSourceFactory).build()

    private val listener =
        object : Player.Listener {
            override fun onPlayWhenReadyChanged(
                playWhenReady: Boolean,
                reason: Int,
            ) {
                // Every "play": the app's buttons and the system's media controls, which talk to the player directly.
                if (playWhenReady && reason == Player.PLAY_WHEN_READY_CHANGE_REASON_USER_REQUEST) playPressed()
            }

            override fun onIsPlayingChanged(isPlaying: Boolean) {
                if (isPlaying) {
                    tracker.reset()
                    startTicker()
                } else {
                    stopTicker()
                    flushListening()
                    saveNow()
                }
                _state.update { it.copy(playing = isPlaying) }
            }

            override fun onPlaybackStateChanged(playbackState: Int) {
                _state.update { it.copy(buffering = playbackState == Player.STATE_BUFFERING) }
                if (playbackState == Player.STATE_ENDED && book != null) {
                    visit?.over = true
                    finished = true
                    sleep = null
                    exo?.volume = 1f
                    snapshot()
                    flushListening()
                    saveNow()
                }
            }

            override fun onPlayerError(error: PlaybackException) {
                Log.w(TAG, "playback error ${error.errorCodeName}", error)
                val unauthorized = (error.cause as? HttpDataSource.InvalidResponseCodeException)?.responseCode == 401
                if (unauthorized) session?.let { onUnauthorized(it.generation) }
                val load =
                    when {
                        unauthorized -> LoadError.SessionExpired
                        error.errorCode in NETWORK_ERRORS -> LoadError.Offline
                        else -> LoadError.Unexpected
                    }
                _state.update { it.copy(error = load, playing = false, buffering = false) }
            }
        }

    // ---- opening ----

    override fun open(
        itemId: Long,
        play: Boolean,
        startAtS: Double?,
        spanS: Double?,
    ) {
        val current = _state.value
        val span = spanS ?: DEFAULT_MOMENT_S
        if (current.itemId == itemId && current.status == PlayerStatus.Ready) {
            if (startAtS != null) {
                // The real place is stored before the jump; visiting one moment from another keeps the first.
                val was = visit?.returnS ?: positionNow()
                if (visit == null) saveNow()
                visit = Visit(was, null)
                jumpTo(startAtS)
                visit = Visit(was, startAtS + span)
                _state.update { it.copy(visitReturnS = was) }
            } else {
                // "Listen" without a moment: back to the listener's own place.
                returnToPlace()
            }
            if (play) play()
            return
        }
        // Already on its way as asked. A moment on its way is not: a plain open drops it and loads the saved place.
        if (current.itemId == itemId && current.status == PlayerStatus.Loading && startAtS == null && !loadingMoment) return
        loadingMoment = startAtS != null
        loadJob?.cancel()
        loadJob =
            main.launch {
                endSession()
                val prefs = prefsStore.load()
                _state.value =
                    PlayerUiState(
                        itemId = itemId,
                        status = PlayerStatus.Loading,
                        speed = prefs.speed,
                        skipBackS = prefs.skipBackS,
                        skipForwardS = prefs.skipForwardS,
                    )
                startService()
                val signedIn = sessionProvider()
                session = signedIn
                if (signedIn == null) {
                    fail(LoadError.SessionExpired)
                    return@launch
                }
                val api = signedIn.api
                val loaded =
                    try {
                        withContext(Dispatchers.IO) { AudiobookLoader(api, signedIn.downloads, signedIn.progress).load(itemId) }
                    } catch (e: CancellationException) {
                        throw e
                    } catch (e: Exception) {
                        if ((e as? app.moreader.data.api.ApiException)?.isUnauthorized == true) onUnauthorized(signedIn.generation)
                        fail(e.toLoadError())
                        return@launch
                    }
                loadingMoment = false
                begin(api, signedIn.progress, loaded, prefs, play, startAtS, span)
            }
    }

    /** Where the loaded book opened; see [currentBody]. */
    private var openedAtS = 0.0
    private var movedFromOpening = false
    private var watching: Job? = null

    /** Another device's row the listener is being asked about. */
    private var offered: ProgressInfoDto? = null

    private fun begin(
        api: MoreaderApi,
        progressStore: ProgressStore?,
        loaded: Audiobook,
        prefs: PlayerPrefs,
        play: Boolean,
        startAtS: Double? = null,
        spanS: Double = DEFAULT_MOMENT_S,
    ) {
        book = loaded
        finished = false
        tracker = ListeningTracker()
        saver =
            ProgressSaver(
                scope = appScope,
                sink = { body -> progressStore?.keep(loaded.itemId, body) ?: api.putProgress(loaded.itemId, body) },
                settle = { progressStore?.settle(loaded.itemId) },
                // Another device is further: the place is on the phone, the send waits for the answer.
                onStale = { current ->
                    main.launch {
                        // The last save of a book is answered after it was closed. Its place means nothing in the book that
                        // is open now: a jump there would be stored as this one's. The next opening asks again.
                        if (book === loaded) {
                            offered = current
                            _state.update { it.copy(serverPositionS = current.positionS) }
                        }
                    }
                },
                clock = clock,
            )
        val resume = loaded.timeline.resumePosition(loaded.saved)
        openedAtS = resume
        movedFromOpening = false
        offered = null
        if (progressStore != null) watchServer(loaded, progressStore, resume)
        val start = startAtS?.let(loaded.timeline::clamp) ?: resume
        // Before the player is set up: nothing it reports may be saved.
        visit = startAtS?.let { Visit(resume, start + spanS) }
        val player = player()
        val metadata =
            MediaMetadata
                .Builder()
                .setTitle(loaded.title)
                .setArtist(loaded.authors.ifEmpty { null })
                .setAlbumTitle(loaded.title)
                .setArtworkUri(loaded.coverUrl?.let(Uri::parse))
                .setMediaType(MediaMetadata.MEDIA_TYPE_AUDIO_BOOK)
                .setIsPlayable(true)
                .setIsBrowsable(false)
                .build()
        val whole = MediaItem
            .Builder()
            .setMediaId("audiobook:${loaded.itemId}")
            .setMediaMetadata(metadata)
            .build()
        val source =
            ConcatenatingMediaSource2
                .Builder()
                .setMediaSourceFactory(
                    DefaultMediaSourceFactory(dataSourceFactory, DefaultExtractorsFactory().setConstantBitrateSeekingEnabled(true)),
                ).setMediaItem(whole)
                .apply {
                    for (track in loaded.tracks) {
                        val item = MediaItem
                            .Builder()
                            .setUri(track.url)
                            .setMimeType(track.mimeType)
                            .build()
                        add(item, (track.spec.durationS * 1000).toLong().coerceAtLeast(1000))
                    }
                }.build()
        player.setMediaSource(source, (start * 1000).toLong())
        player.setPlaybackSpeed(prefs.speed)
        player.volume = 1f
        player.prepare()
        player.playWhenReady = play
        _state.update {
            it.copy(
                workId = loaded.workId,
                title = loaded.title,
                authors = loaded.authors,
                coverUrl = loaded.coverUrl,
                status = PlayerStatus.Ready,
                totalS = loaded.timeline.totalS,
                positionS = start,
                chapters = loaded.chapters,
                chapterIndex = Chapters.indexAt(loaded.chapters, start),
                visitReturnS = visit?.returnS,
            )
        }
    }

    /**
     * Another device's later position, when the server can be asked: offered, or during a visit to a clipping taken
     * as the place to go back to.
     */
    private fun watchServer(
        loaded: Audiobook,
        progressStore: ProgressStore,
        resumeS: Double,
    ) {
        watching?.cancel()
        watching =
            main.launch {
                val theirs = progressStore.movedElsewhere(loaded.itemId, loaded.startRow) ?: return@launch
                val at = theirs.positionS ?: return@launch
                if (book !== loaded || kotlin.math.abs(at - resumeS) < NEWER_THRESHOLD_S) return@launch
                val visiting = visit
                if (visiting != null && !progressStore.unsent(loaded.itemId)) {
                    progressStore.answer(theirs, jump = true)
                    visiting.returnS = at
                    openedAtS = at
                    movedFromOpening = false
                    _state.update { it.copy(visitReturnS = at) }
                } else {
                    offered = theirs
                    _state.update { it.copy(serverPositionS = at) }
                }
            }
    }

    private fun fail(error: LoadError) {
        _state.update { it.copy(status = PlayerStatus.Error, error = error, playing = false) }
    }

    private fun startService() {
        try {
            context.startService(Intent(context, PlaybackService::class.java))
        } catch (e: IllegalStateException) {
            // Started from the background on a recent Android: playback works, the notification waits for the next start.
            Log.w(TAG, "could not start the playback service", e)
        }
    }

    // ---- controls ----

    override fun play() {
        val player = exo ?: return
        if (_state.value.status != PlayerStatus.Ready) return
        val s = _state.value
        if (s.totalS > 0 && s.positionS >= s.totalS - 0.5) {
            finished = false
            player.seekTo(0)
        }
        if (player.playerError != null) player.prepare()
        player.volume = 1f
        player.play()
        // Also when the player already meant to play (after a seek, or at the end of the book): no event tells of it.
        playPressed()
        _state.update { it.copy(error = null) }
    }

    override fun pause() {
        exo?.pause()
    }

    override fun toggle() {
        if (_state.value.playing) pause() else play()
    }

    /** The listener moving by hand: the scrubber, the chapters, the skip buttons, the system's seek bar. */
    override fun seekTo(positionS: Double) {
        visit?.let {
            it.over = true
            // Moving about by hand: the moment no longer stops the player at its end.
            it.stopAtS = null
        }
        jumpTo(positionS)
    }

    private fun jumpTo(positionS: Double) {
        val player = exo ?: return
        val b = book ?: return
        val target = b.timeline.clamp(positionS)
        finished = false
        tracker.reset()
        player.seekTo((target * 1000).toLong())
        snapshot()
        // Playing: the next 15 s save picks it up. Paused: nothing else would send it, so send it now.
        if (_state.value.playing) saveSoon() else saveNow()
    }

    /** Stops once at the end of the visited moment; true when it did. Asked by the ticker. */
    internal fun stopAtMomentEnd(position: Double): Boolean {
        val visiting = visit ?: return false
        val stopAt = visiting.stopAtS ?: return false
        if (position < stopAt) return false
        visiting.stopAtS = null
        visiting.over = true
        exo?.pause()
        snapshot()
        return true
    }

    /** Play was pressed, here or on a system control: after a visit that was over, this is "Continue from here". */
    internal fun playPressed() {
        if (visit?.over == true) keepThisPlace()
    }

    /** Ends the visit where the player is: from now on that is the listener's place. */
    private fun keepThisPlace() {
        endVisit()
        saveNow()
    }

    override fun skipBack() = seekTo(positionNow() - _state.value.skipBackS)

    override fun skipForward() = seekTo(positionNow() + _state.value.skipForwardS)

    override fun previousChapter() {
        val b = book ?: return
        seekTo(Chapters.previousStart(b.chapters, positionNow()))
    }

    override fun nextChapter() {
        val b = book ?: return
        Chapters.nextStart(b.chapters, positionNow())?.let(::seekTo)
    }

    override fun goToChapter(index: Int) {
        val c = book?.chapters?.getOrNull(index) ?: return
        seekTo(c.startS)
    }

    override fun setSpeed(speed: Float) {
        if (speed !in PlayerChoices.SPEEDS) return
        exo?.setPlaybackSpeed(speed)
        _state.update { it.copy(speed = speed) }
        appScope.launch { prefsStore.saveSpeed(speed) }
    }

    override fun setSkipSeconds(
        back: Int,
        forward: Int,
    ) {
        _state.update { it.copy(skipBackS = back, skipForwardS = forward) }
        appScope.launch { prefsStore.saveSkip(back, forward) }
    }

    override fun startSleep(spec: SleepSpec) {
        val b = book ?: return
        val end = Chapters.currentSectionEnd(b.timeline, b.chapters, positionNow())
        sleep = SleepTimer.start(spec, clock(), end)
        snapshot()
    }

    override fun cancelSleep() {
        sleep = null
        exo?.volume = 1f
        snapshot()
    }

    override fun acceptServerPosition() {
        val target = _state.value.serverPositionS ?: return
        val theirs = offered
        val store = session?.progress
        offered = null
        _state.update { it.copy(serverPositionS = null) }
        main.launch {
            if (theirs != null) store?.answer(theirs, jump = true)
            seekTo(target)
        }
    }

    override fun returnToPlace() {
        val at = visit?.returnS ?: return
        endVisit()
        jumpTo(at)
    }

    override fun continueFromHere() {
        if (visit == null) return
        keepThisPlace()
        play()
    }

    private fun endVisit() {
        visit = null
        _state.update { it.copy(visitReturnS = null) }
    }

    /** "Stay": an answer. What is here is sent only if the listener moved from where the book opened. */
    override fun dismissServerPosition() {
        val theirs = offered
        val store = session?.progress
        offered = null
        _state.update { it.copy(serverPositionS = null) }
        if (theirs != null && store != null) {
            main.launch {
                store.answer(theirs, jump = false)
                saveNow()
            }
        }
    }

    override fun fileIdAt(positionS: Double): Long? {
        val b = book ?: return null
        val index = b.timeline.locate(b.timeline.clamp(positionS)).index
        return b.tracks
            .getOrNull(index)
            ?.spec
            ?.fileId
            ?.takeIf { it > 0 }
    }

    /** The position the service shows and the UI reads, in seconds on the whole book. */
    fun positionNow(): Double = exo?.let { it.currentPosition / 1000.0 } ?: _state.value.positionS

    /** Skip amounts for the system controls (notification, headset), in milliseconds. */
    fun skipBackMs() = _state.value.skipBackS * 1000L

    fun skipForwardMs() = _state.value.skipForwardS * 1000L

    override fun close() {
        closeNow()
    }

    /**
     * Like [close], and waits until the last position and the last listening time have been handed to the
     * server and the outbox. Sign-out calls this while the token still works.
     */
    suspend fun closeAndFlush() {
        withContext(Dispatchers.Main.immediate) { closeNow() }.joinAll()
    }

    private fun closeNow(): List<Job> {
        loadJob?.cancel()
        val pending = endSession()
        exo?.release()
        exo = null
        _state.value = PlayerUiState()
        if (!keepService()) context.stopService(Intent(context, PlaybackService::class.java))
        return pending
    }

    // ---- ticking, saving, listening ----

    private fun startTicker() {
        if (ticker?.isActive == true) return
        ticker =
            main.launch {
                while (true) {
                    tick()
                    delay(TICK_MS)
                }
            }
    }

    private fun stopTicker() {
        ticker?.cancel()
        ticker = null
        snapshot()
    }

    private fun tick() {
        val player = exo ?: return
        val position = snapshot()
        if (player.isPlaying) {
            tracker.tick(clock())?.let(::queueListening)
            if (stopAtMomentEnd(position)) return
            val timer = sleep.tick(clock(), position, _state.value.speed)
            if (timer.fire) {
                sleep = null
                player.pause()
                player.volume = 1f
                snapshot()
                return
            }
            player.volume = timer.volume
            saveSoon()
        }
    }

    /** Copies the player's position, the chapter and the sleep timer into the UI state; returns the position. */
    private fun snapshot(): Double {
        val b = book ?: return _state.value.positionS
        val position = b.timeline.clamp(positionNow())
        _state.update {
            it.copy(
                positionS = position,
                chapterIndex = Chapters.indexAt(b.chapters, position),
                sleep = sleep,
                sleepRemainingMs = sleep.remainingMs(clock()),
            )
        }
        return position
    }

    private fun currentBody(): app.moreader.data.api.PutProgressRequestDto? {
        val b = book ?: return null
        if (visit != null) return null
        val position = if (finished) b.timeline.totalS else b.timeline.clamp(positionNow())
        // Opening is not listening: the place it opened at is not saved back over what another device may have.
        if (!movedFromOpening && kotlin.math.abs(position - openedAtS) < 1.0) return null
        movedFromOpening = true
        val at = b.timeline.locate(position)
        return ProgressBodies.audio(
            fileId = b.tracks
                .getOrNull(at.index)
                ?.spec
                ?.fileId ?: 0,
            positionS = position,
            offsetS = at.offsetS,
            totalS = b.timeline.totalS,
            finished = finished,
            nowS = clock() / 1000,
        )
    }

    private fun saveSoon() {
        currentBody()?.let { saver?.offer(it) }
    }

    private fun saveNow(): Job? {
        val s = saver ?: return null
        currentBody()?.let { s.offer(it) }
        return appScope.launch { s.flush() }
    }

    /** Stores a chunk of listening time in the outbox (which sends it, now or when the network is back). */
    internal fun queueListening(chunk: ListeningChunk): Job? {
        val id = book?.itemId ?: return null
        val signedIn = session ?: return null
        // Nothing about a book that is only on this phone goes to the server (ADR 0024).
        if (PhoneIds.isPhone(id)) return null
        return appScope.launch { listeningOutbox.enqueue(signedIn.serverId, signedIn.userId, id, chunk) }
    }

    private fun flushListening(): Job? = tracker.flush(clock())?.let(::queueListening)

    /**
     * Saves and uploads what is pending for the current book, and lets go of it. Returns the jobs that
     * hand the last position and listening time over (a caller that must wait for them can).
     */
    private fun endSession(): List<Job> {
        watching?.cancel()
        val pending = mutableListOf<Job>()
        if (book != null) {
            ticker?.cancel()
            ticker = null
            flushListening()?.let(pending::add)
            saveNow()?.let(pending::add)
        }
        // Forget the book BEFORE stopping the player: stopping makes the position jump back to 0, and the
        // listener's save would write that over the real one.
        book = null
        saver = null
        visit = null
        sleep = null
        finished = false
        exo?.stop()
        exo?.clearMediaItems()
        return pending
    }

    private companion object {
        const val TAG = "PlaybackManager"
        const val TICK_MS = 500L

        /** A difference smaller than this from another device is not worth asking about. */
        const val NEWER_THRESHOLD_S = 10.0

        /** A moment without a length of its own. */
        const val DEFAULT_MOMENT_S = 30.0

        val NETWORK_ERRORS =
            setOf(
                PlaybackException.ERROR_CODE_IO_NETWORK_CONNECTION_FAILED,
                PlaybackException.ERROR_CODE_IO_NETWORK_CONNECTION_TIMEOUT,
            )
    }
}
