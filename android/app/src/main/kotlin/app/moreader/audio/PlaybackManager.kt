package app.moreader.audio

import android.content.Context
import android.content.Intent
import android.database.SQLException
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
import app.moreader.data.asItIsNow
import app.moreader.data.db.PlayMarkEntity
import app.moreader.data.db.PlayerBookEntity
import app.moreader.data.db.PlayerDao
import app.moreader.data.download.LocalDownloads
import app.moreader.data.instep.InStepPort
import app.moreader.data.net.forTransfers
import app.moreader.data.phone.PhoneIds
import app.moreader.data.repo.LoadError
import app.moreader.data.repo.toLoadError
import app.moreader.data.sync.ProgressStore
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineExceptionHandler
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
import java.util.concurrent.ConcurrentHashMap
import kotlin.coroutines.EmptyCoroutineContext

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
    /** The other format's place (ADR 0040). */
    val inStep: InStepPort? = null,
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
    /** Per-book sound settings and "Where I was"; null keeps nothing (tests of other things). */
    private val playerDao: PlayerDao? = null,
    private val shake: ShakeSensor = ShakeSensor.None,
    private val resumeStore: ResumeStore? = null,
) : PlaybackPort {
    /** What nobody expected goes where [appScope] sends it, and the book plays on. */
    private val main =
        CoroutineScope(
            SupervisorJob() + Dispatchers.Main.immediate +
                (appScope.coroutineContext[CoroutineExceptionHandler] ?: EmptyCoroutineContext),
        )
    private val _state = MutableStateFlow(PlayerUiState())
    override val state: StateFlow<PlayerUiState> = _state.asStateFlow()

    private val httpDataSourceFactory = OkHttpDataSource.Factory(httpClient.forTransfers())

    /**
     * What the player reads from: `file:` URIs (a downloaded book) from the disk, everything else over the app's HTTP
     * client ([DefaultDataSource] hands http(s) to the factory it is given).
     */
    private val dataSourceFactory: DataSource.Factory = DefaultDataSource.Factory(context, httpDataSourceFactory)
    private var exo: ExoPlayer? = null
    private val exoState = MutableStateFlow<ExoPlayer?>(null)

    /** The ExoPlayer, or null after [close] released it: the session must then wrap a new one. */
    val playerNow: StateFlow<ExoPlayer?> = exoState.asStateFlow()
    private val loudness = Loudness()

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

    /** The running timer's choice, for a shake or "play" to start it again. */
    private var sleepSpec: SleepSpec? = null

    /** Open from the start of the fade until [SleepRules.AFTER_MS] after the timer fired. */
    private var shakeWindow: SleepSpec? = null
    private var shakeClose: Job? = null

    // ---- pauses and jumps ----

    private class PauseMark(
        val positionS: Double,
        val atMs: Long,
        /** Already taken back when the pause began (the sleep timer). */
        val backS: Double,
    )

    private var pause: PauseMark? = null

    /** Playing was heard since the last pause was noted. */
    private var wasPlaying = false

    /**
     * Set after going back by itself: nothing is saved until playing passes this place again, so that other devices
     * never take the step back for the listener's wish.
     */
    private var heldUntilS: Double? = null

    private var undoAtMs = 0L
    private var undoHeardMs = 0L

    /** The book was opened from a headset, the car or the notification: no question can be seen. */
    private var fromOutside = false

    /** A "play" that came while the book was still loading. */
    private var playWanted = false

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
                exoState.value = it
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
                if (!playWhenReady) notePause()
            }

            override fun onPlaybackSuppressionReasonChanged(playbackSuppressionReason: Int) {
                // A call: the player means to play and cannot.
                if (playbackSuppressionReason == Player.PLAYBACK_SUPPRESSION_REASON_NONE) {
                    rewindForResume()
                } else {
                    notePause()
                }
            }

            override fun onAudioSessionIdChanged(audioSessionId: Int) {
                loudness.apply(audioSessionId, _state.value.louder)
            }

            override fun onIsPlayingChanged(isPlaying: Boolean) {
                if (isPlaying) {
                    wasPlaying = true
                    tracker.reset()
                    startTicker()
                } else {
                    notePause()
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
                    pause = null
                    wasPlaying = false
                    sleep = null
                    closeShakeWindow()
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
    ) = openAt(itemId, play, startAtS, spanS, outside = false)

    override fun playFrom(
        itemId: Long,
        positionS: Double,
    ) {
        val current = _state.value
        if (current.itemId == itemId && current.status == PlayerStatus.Ready) {
            seekTo(positionS)
            play()
            return
        }
        playWanted = false
        openAt(itemId, play = true, startAtS = null, spanS = null, outside = false, from = positionS)
    }

    /**
     * Opened by the car, the headset or the system: with [chapter] from there, else at the newest place. Nobody can be
     * asked about another device, so a later place of one is taken when nothing of ours waits to be sent.
     */
    fun openFromOutside(
        itemId: Long,
        chapter: Int? = null,
    ) {
        playWanted = false
        openAt(itemId, play = false, startAtS = null, spanS = null, outside = true, chapter = chapter)
    }

    private fun openAt(
        itemId: Long,
        play: Boolean,
        startAtS: Double?,
        spanS: Double?,
        outside: Boolean,
        chapter: Int? = null,
        from: Double? = null,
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
                if (outside) fromOutside = true
                chapter?.let(::goToChapter)
                // Reading may have gone on since the book was paused.
                if (!outside && (!current.playing || session?.inStep?.isAsked(itemId) == true)) offerInStep(itemId, positionNow())
            }
            if (play) play()
            return
        }
        // Already on its way as asked. A moment on its way is not: a plain open drops it and loads the saved place.
        if (current.itemId == itemId && current.status == PlayerStatus.Loading && startAtS == null && !loadingMoment &&
            chapter == null && from == null
        ) {
            return
        }
        loadingMoment = startAtS != null
        loadJob?.cancel()
        // Said at once: the car's "play" follows its choice in the same breath, and must find the book on its way.
        endSession()
        _state.value = PlayerUiState(itemId = itemId, status = PlayerStatus.Loading)
        loadJob =
            main.launch {
                val prefs = prefsStore.load()
                _state.value =
                    PlayerUiState(
                        itemId = itemId,
                        status = PlayerStatus.Loading,
                        speed = prefs.speed,
                        skipBackS = prefs.skipBackS,
                        skipForwardS = prefs.skipForwardS,
                        rewindAfterPause = prefs.rewindAfterPause,
                        chapterButtons = prefs.chapterButtons,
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
                val serverId = if (PhoneIds.isPhone(itemId)) PhoneIds.SERVER_ID else signedIn.serverId
                var sound = PlayerBookEntity(serverId, itemId, prefs.speed, false, false)
                var marks = emptyList<PlayMarkEntity>()
                try {
                    marks = playerDao?.marks(serverId, itemId).orEmpty()
                    val stored = playerDao?.book(serverId, itemId)
                    if (stored != null) sound = stored else playerDao?.putBook(sound)
                } catch (e: SQLException) {
                    // A full phone: how the book sounds is not kept, and it plays all the same.
                    Log.w(TAG, "what the player keeps of a book is not to be had", e)
                }
                fromOutside = outside
                begin(api, signedIn.progress, loaded, prefs, play || playWanted, startAtS, span, sound, marks, chapter, from)
                playWanted = false
            }
    }

    private var asking: Job? = null

    /** "You read on, to about here", when the ebook was used after this audiobook was. */
    private fun offerInStep(
        itemId: Long,
        hereS: Double,
    ) {
        val port = session?.inStep ?: return
        asking?.cancel()
        asking =
            main.launch {
                val offer = withContext(Dispatchers.IO) { port.forListening(itemId, hereS) }
                if (book?.itemId != itemId || visit != null) return@launch
                if (offer?.asked == true) {
                    seekTo(offer.seconds)
                } else {
                    _state.update { it.copy(inStep = offer) }
                }
            }
    }

    override fun acceptInStep() {
        val offer = _state.value.inStep ?: return
        seekTo(offer.seconds)
    }

    override fun dismissInStep() {
        val offer = _state.value.inStep ?: return
        val itemId = _state.value.itemId ?: return
        val port = session?.inStep
        _state.update { it.copy(inStep = null) }
        appScope.launch { port?.decline(itemId, offer.seconds) }
    }

    /** Where the loaded book opened; see [currentBody]. */
    private var openedAtS = 0.0
    private var movedFromOpening = false

    /** The place that was given to be stored last. A player that only stands there says it once: each time it says when, too. */
    private var toldS: Double? = null
    private var watching: Job? = null

    /** Another device's row the listener is being asked about. */
    private var offered: ProgressInfoDto? = null

    private fun begin(
        api: MoreaderApi,
        progressStore: ProgressStore?,
        loaded: Audiobook,
        prefs: PlayerPrefs,
        play: Boolean,
        startAtS: Double?,
        spanS: Double,
        sound: PlayerBookEntity,
        marks: List<PlayMarkEntity>,
        chapter: Int?,
        from: Double?,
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
        toldS = null
        offered = null
        if (progressStore != null) watchServer(loaded, progressStore, resume)
        // A chapter chosen in the car is a choice of place, as one in the app.
        val chosen = from?.let(loaded.timeline::clamp) ?: chapter?.let { loaded.chapters.getOrNull(it)?.startS }
        var start = startAtS?.let(loaded.timeline::clamp) ?: chosen ?: resume
        heldUntilS = null
        wasPlaying = false
        // The pause that ended the last time, if the place is still where it was.
        pause = marks.firstOrNull()?.takeIf { it.kind == MARK_PAUSE }?.let { PauseMark(it.positionS, it.at, it.backS) }
        if (startAtS != null || chosen != null) pause = null
        // Before the player is set up: nothing it reports may be saved.
        visit = startAtS?.let { Visit(resume, start + spanS) }
        val player = player()
        val metadata =
            MediaMetadata
                .Builder()
                .setTitle(loaded.title)
                .setArtist(loaded.authors.ifEmpty { null })
                .setAlbumTitle(loaded.title)
                // Through our provider: the car reads it too, and the token stays here.
                .setArtworkUri(loaded.coverUrl?.let { CarCovers.uri(context, CarIds.coverKey(loaded.workId, loaded.itemId)) })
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
        if (play) {
            rewound(loaded, start, prefs.rewindAfterPause)?.let {
                heldUntilS = start
                start = it
            }
            pause = null
        }
        player.setMediaSource(source, (start * 1000).toLong())
        player.setPlaybackSpeed(sound.speed)
        player.skipSilenceEnabled = sound.skipSilence
        loudness.apply(player.audioSessionId, sound.louder)
        player.volume = 1f
        player.prepare()
        player.playWhenReady = play
        if (loaded.coverUrl != null) CarCovers.grant(context, CarIds.coverKey(loaded.workId, loaded.itemId))
        if (startAtS == null) resumeStore?.save(loaded.itemId)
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
                speed = sound.speed,
                skipSilence = sound.skipSilence,
                louder = sound.louder,
                undoS = null,
                marks = marks.map { m -> PlayMark(m.positionS, m.kind == MARK_JUMP, m.at) },
            )
        }
        if (chosen != null) {
            movedFromOpening = true
            if (kotlin.math.abs(resume - chosen) > Jumps.SAME_S) offerUndo(resume)
        }
        // Nobody can be asked in the car or from a headset; a moment or a chosen place is no question.
        if (!fromOutside && startAtS == null && chosen == null) offerInStep(loaded.itemId, resume)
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
        watch(loaded, progressStore, loaded.startRow) { resumeS }
    }

    private fun watch(
        loaded: Audiobook,
        progressStore: ProgressStore,
        from: ProgressInfoDto?,
        hereS: () -> Double,
    ) {
        watching?.cancel()
        watching =
            main.launch {
                val theirs = progressStore.movedElsewhere(loaded.itemId, from) ?: return@launch
                val at = theirs.positionS ?: return@launch
                if (book !== loaded || kotlin.math.abs(at - hereS()) < NEWER_THRESHOLD_S) return@launch
                val visiting = visit
                if (visiting != null && !progressStore.unsent(loaded.itemId)) {
                    progressStore.answer(theirs, jump = true)
                    visiting.returnS = at
                    openedAtS = at
                    movedFromOpening = false
                    _state.update { it.copy(visitReturnS = at) }
                } else if (fromOutside && visiting == null && !progressStore.unsent(loaded.itemId)) {
                    // Asked for where no question can be seen: nothing of ours is lost by going there.
                    progressStore.answer(theirs, jump = true)
                    val here = positionNow()
                    addMark(MARK_JUMP, here)
                    offerUndo(here)
                    openedAtS = at
                    movedFromOpening = false
                    pause = null
                    heldUntilS = null
                    exo?.seekTo((loaded.timeline.clamp(at) * 1000).toLong())
                    snapshot()
                } else {
                    offered = theirs
                    _state.update { it.copy(serverPositionS = at) }
                }
            }
    }

    private fun fail(error: LoadError) {
        playWanted = false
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
        if (_state.value.status == PlayerStatus.Loading) {
            playWanted = true
            return
        }
        val player = exo ?: return
        if (_state.value.status != PlayerStatus.Ready) return
        fromOutside = false
        val s = _state.value
        if (s.totalS > 0 && s.positionS >= s.totalS - 0.5) {
            finished = false
            player.seekTo(0)
        }
        if (player.playerError != null) player.prepare()
        player.volume = 1f
        rewindForResume()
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
    override fun seekTo(positionS: Double) = moveByHand(positionS, explicit = true)

    /** [explicit]: to a chapter, a bookmark or along the bar, which can be undone however short. */
    private fun moveByHand(
        positionS: Double,
        explicit: Boolean,
    ) {
        // Moved by hand: the offer of another place is answered.
        if (explicit) {
            asking?.cancel()
            _state.update { it.copy(inStep = null) }
        }
        visit?.let {
            it.over = true
            // Moving about by hand: the moment no longer stops the player at its end.
            it.stopAtS = null
        }
        val from = positionNow()
        val to = book?.timeline?.clamp(positionS) ?: return
        // A visit has its own way back.
        if (visit == null && Jumps.isJump(from, to, explicit)) {
            addMark(MARK_JUMP, from)
            offerUndo(from)
        }
        jumpTo(positionS)
    }

    private fun offerUndo(fromS: Double) {
        val now = clock()
        val series = _state.value.undoS != null && now - undoAtMs < Jumps.SERIES_MS
        undoAtMs = now
        undoHeardMs = 0
        if (!series) _state.update { it.copy(undoS = fromS) }
    }

    override fun undoJump() {
        val to = _state.value.undoS ?: return
        _state.update { it.copy(undoS = null) }
        jumpTo(to)
    }

    private fun jumpTo(positionS: Double) {
        val player = exo ?: return
        val b = book ?: return
        val target = b.timeline.clamp(positionS)
        finished = false
        // The listener chose a place: nothing is taken back from it.
        pause = null
        heldUntilS = null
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
        // During the sleep timer's fade and just after it, "play" means "give me that time again".
        if (shakeWindow != null) restartSleep()
        if (visit?.over == true) keepThisPlace()
        rewindForResume()
    }

    /** "Play" from the headset, the car or the notification, which talk to the player and not to this class. */
    internal fun playFromOutside() {
        fromOutside = true
        rewindForResume()
    }

    /** A "play" for a book that is not there yet. */
    internal fun wantPlay() {
        playWanted = true
    }

    /** Where playing goes on after the noted pause, or null for where it is. */
    private fun rewound(
        loaded: Audiobook,
        positionS: Double,
        enabled: Boolean,
    ): Double? {
        val mark = pause ?: return null
        if (!enabled || visit != null) return null
        val chapter = loaded.chapters.getOrNull(Chapters.indexAt(loaded.chapters, positionS))
        return Rewind.target(positionS, mark.positionS, mark.backS, clock() - mark.atMs, chapter?.startS ?: 0.0)
    }

    /** Goes back a little after a pause, once; never saved as a move backwards ([heldUntilS]). */
    internal fun rewindForResume() {
        val loaded = book ?: return
        val mark = pause ?: return
        val position = loaded.timeline.clamp(positionNow())
        val target = rewound(loaded, position, _state.value.rewindAfterPause)
        pause = null
        if (target != null) {
            heldUntilS = position
            exo?.seekTo((target * 1000).toLong())
            snapshot()
        }
        // Long enough for another device to have gone on: ask again.
        val store = session?.progress
        if (store != null && visit == null && offered == null && clock() - mark.atMs > ASK_AGAIN_MS) {
            main.launch { if (book === loaded) watch(loaded, store, store.local(loaded.itemId)) { position } }
        }
    }

    /** Playing stopped (not for want of data): remembered, in memory and in "Where I was". */
    internal fun notePause() {
        val player = exo ?: return
        if (!wasPlaying) return
        if (player.playWhenReady && player.playbackSuppressionReason == Player.PLAYBACK_SUPPRESSION_REASON_NONE) return
        wasPlaying = false
        // A paused fade: if nothing else happens, the sensor does not stay on.
        if (shakeWindow != null && sleep != null) closeShakeLater()
        if (book == null || visit != null || finished) return
        val at = positionNow()
        pause = PauseMark(at, clock(), 0.0)
        addMark(MARK_PAUSE, at)
    }

    private fun addMark(
        kind: String,
        positionS: Double,
        backS: Double = 0.0,
    ) {
        val id = book?.itemId ?: return
        val signedIn = session ?: return
        val serverId = if (PhoneIds.isPhone(id)) PhoneIds.SERVER_ID else signedIn.serverId
        val now = clock()
        val mark = PlayMark(positionS, kind == MARK_JUMP, now)
        _state.update { s ->
            val rest = s.marks.dropWhile { kotlin.math.abs(it.positionS - positionS) < Jumps.SAME_S }
            s.copy(marks = (listOf(mark) + rest).take(Jumps.KEPT))
        }
        val dao = playerDao ?: return
        keep { dao.addMark(PlayMarkEntity(0, serverId, id, kind, positionS, backS, now), Jumps.KEPT, Jumps.SAME_S) }
    }

    /**
     * Writes of the player to the phone's own tables that are on their way. Whoever empties or closes those tables waits
     * for them first ([awaitKept]): one that came after a sign-out would bring back what was erased.
     */
    private val keeping: MutableSet<Job> = ConcurrentHashMap.newKeySet()

    private fun keep(write: suspend () -> Unit) {
        val job = appScope.launch { write() }
        keeping += job
        job.invokeOnCompletion { keeping -= job }
    }

    /** Until what the player wrote down for this phone is stored. */
    suspend fun awaitKept() = keeping.asItIsNow().joinAll()

    /** Ends the visit where the player is: from now on that is the listener's place. */
    private fun keepThisPlace() {
        endVisit()
        saveNow()
    }

    override fun skipBack() = moveByHand(positionNow() - _state.value.skipBackS, explicit = false)

    override fun skipForward() = moveByHand(positionNow() + _state.value.skipForwardS, explicit = false)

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
        // The book's, and the one the next new book starts with.
        appScope.launch { prefsStore.saveSpeed(speed) }
        saveSound()
    }

    override fun setSkipSilence(on: Boolean) {
        _state.update { it.copy(skipSilence = on) }
        applySkipSilence(positionNow())
        saveSound()
    }

    override fun setLouder(on: Boolean) {
        _state.update { it.copy(louder = on) }
        exo?.let { loudness.apply(it.audioSessionId, on) }
        saveSound()
    }

    override fun setRewindAfterPause(on: Boolean) {
        _state.update { it.copy(rewindAfterPause = on) }
        appScope.launch { prefsStore.saveRewind(on) }
    }

    override fun setChapterButtons(on: Boolean) {
        _state.update { it.copy(chapterButtons = on) }
        appScope.launch { prefsStore.saveChapterButtons(on) }
    }

    private fun saveSound() {
        val s = _state.value
        val id = book?.itemId ?: return
        val signedIn = session ?: return
        val dao = playerDao ?: return
        val serverId = if (PhoneIds.isPhone(id)) PhoneIds.SERVER_ID else signedIn.serverId
        keep { dao.putBook(PlayerBookEntity(serverId, id, s.speed, s.skipSilence, s.louder)) }
    }

    private fun applySkipSilence(position: Double) {
        val player = exo ?: return
        val s = _state.value
        val on = SleepRules.skipSilence(s.skipSilence, sleep, position, s.speed)
        if (player.skipSilenceEnabled != on) player.skipSilenceEnabled = on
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
        closeShakeWindow()
        val end = Chapters.currentSectionEnd(b.timeline, b.chapters, positionNow())
        sleepSpec = spec
        sleep = SleepTimer.start(spec, clock(), end)
        exo?.volume = 1f
        applySkipSilence(snapshot())
    }

    override fun cancelSleep() {
        closeShakeWindow()
        sleep = null
        exo?.volume = 1f
        applySkipSilence(snapshot())
    }

    private fun openShakeWindow() {
        val spec = sleepSpec ?: return
        if (shakeWindow != null) return
        shakeWindow = spec
        shake.start { main.launch { shaken() } }
    }

    private fun closeShakeWindow() {
        shakeClose?.cancel()
        shakeClose = null
        if (shakeWindow == null) return
        shakeWindow = null
        shake.stop()
    }

    private fun closeShakeLater() {
        shakeClose?.cancel()
        shake.stayAwake(SleepRules.AFTER_MS + SleepTimer.FADE_MS)
        shakeClose =
            main.launch {
                delay(SleepRules.AFTER_MS + if (sleep != null) SleepTimer.FADE_MS else 0)
                closeShakeWindow()
            }
    }

    internal fun shaken() {
        if (shakeWindow == null) return
        val player = exo ?: return
        restartSleep()
        if (!player.playWhenReady) play()
    }

    /** The same timer again, from here. */
    private fun restartSleep() {
        val spec = shakeWindow ?: return
        val b = book ?: return
        closeShakeWindow()
        val position = b.timeline.clamp(positionNow())
        val end = SleepRules.restartEnd(b.timeline, b.chapters, position, _state.value.speed)
        sleepSpec = spec
        sleep = SleepTimer.start(spec, clock(), end)
        exo?.volume = 1f
        applySkipSilence(snapshot())
    }

    /** The timer ran out: the place goes back by the length of the fade, and the book stops. */
    internal fun sleepFired() {
        val player = exo ?: return
        val b = book ?: return
        openShakeWindow()
        val from = b.timeline.clamp(positionNow())
        val chapter = b.chapters.getOrNull(Chapters.indexAt(b.chapters, from))
        val to = SleepRules.backFrom(from, _state.value.speed, chapter?.startS ?: 0.0)
        sleep = null
        applySkipSilence(from)
        val visiting = visit != null
        // This pause is noted here, with what it already took back.
        wasPlaying = false
        heldUntilS = null
        player.seekTo((to * 1000).toLong())
        player.pause()
        player.volume = 1f
        if (!visiting) {
            pause = PauseMark(to, clock(), from - to)
            addMark(MARK_PAUSE, to, from - to)
        }
        snapshot()
        saveNow()
        if (shakeWindow != null) closeShakeLater()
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
                // The same place, after theirs.
                toldS = null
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
    override fun positionNow(): Double = exo?.let { it.currentPosition / 1000.0 } ?: _state.value.positionS

    /** The book "play" resumes when nothing is loaded. */
    val resumeItemId: Long? get() = resumeStore?.itemId

    /** Skip amounts for the system controls (notification, headset), in milliseconds. */
    fun skipBackMs() = _state.value.skipBackS * 1000L

    fun skipForwardMs() = _state.value.skipForwardS * 1000L

    override fun close() {
        closeNow()
    }

    /**
     * Like [close], and waits until the last position and the last listening time have been handed to the
     * server and the outbox, and "Where I was" is stored. Sign-out calls this while the token still works.
     */
    suspend fun closeAndFlush() {
        withContext(Dispatchers.Main.immediate) { closeNow() }.joinAll()
        awaitKept()
    }

    private fun closeNow(): List<Job> {
        loadJob?.cancel()
        playWanted = false
        val pending = endSession()
        loudness.release()
        exo?.release()
        exo = null
        exoState.value = null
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
            if (_state.value.undoS != null) {
                undoHeardMs += TICK_MS
                if (undoHeardMs >= Jumps.OFFER_MS) _state.update { it.copy(undoS = null) }
            }
            val timer = sleep.tick(clock(), position, _state.value.speed)
            if (timer.fire) {
                sleepFired()
                return
            }
            if (timer.volume < 1f) openShakeWindow()
            player.volume = timer.volume
            applySkipSilence(position)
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
        heldUntilS?.let {
            // Taken back by itself and not yet heard again: the stored place stays.
            if (position < it - 0.5) return null
            heldUntilS = null
        }
        // Opening is not listening: the place it opened at is not saved back over what another device may have.
        if (!movedFromOpening && kotlin.math.abs(position - openedAtS) < 1.0) return null
        // Closed days after it was paused: that is not where the listener is now, they may have read on.
        if (exo?.isPlaying != true && toldS?.let { kotlin.math.abs(position - it) < 0.5 } == true) return null
        movedFromOpening = true
        toldS = position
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
            // Closed while playing: that is a pause too.
            if (wasPlaying && visit == null && !finished) addMark(MARK_PAUSE, positionNow())
            wasPlaying = false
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
        pause = null
        heldUntilS = null
        closeShakeWindow()
        exo?.stop()
        exo?.clearMediaItems()
        return pending
    }

    private companion object {
        const val TAG = "PlaybackManager"
        const val TICK_MS = 500L
        const val MARK_PAUSE = "pause"
        const val MARK_JUMP = "jump"

        /** After a pause this long the server is asked again where the book is. */
        const val ASK_AGAIN_MS = 5 * 60_000L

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
