package app.moreader.audio

import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.ForwardingPlayer
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.session.CommandButton
import androidx.media3.session.DefaultMediaNotificationProvider
import androidx.media3.session.MediaSession
import androidx.media3.session.MediaSessionService
import app.moreader.MainActivity
import app.moreader.MoreaderApplication
import app.moreader.R
import app.moreader.i18n.AppLocales
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch

/**
 * Keeps the audiobook playing in the background and shows it on the lock screen, in the
 * notification and to Bluetooth and headset buttons, through a Media3 [MediaSession].
 *
 * The player itself belongs to [PlaybackManager] (so the app UI and the session control the same
 * player); this service only wraps it. Android Auto is not declared yet: it needs a
 * MediaLibraryService with a browse tree and a way to resolve a media id into the concatenated book,
 * see android/README.md.
 */
@OptIn(UnstableApi::class)
class PlaybackService : MediaSessionService() {
    private var session: MediaSession? = null
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private var book: Pair<ExoPlayer, Player>? = null

    /** The audiobook as the session sees it (one wrapper per ExoPlayer: closing the player makes a new one). */
    private fun bookPlayer(manager: PlaybackManager): Player {
        val exo = manager.player()
        return book?.takeIf { it.first === exo }?.second ?: BookPlayer(exo, manager).also { book = exo to it }
    }

    override fun attachBaseContext(newBase: Context) = super.attachBaseContext(AppLocales.wrap(newBase))

    override fun onCreate() {
        super.onCreate()
        val container = (application as MoreaderApplication).container
        val manager = container.playback
        val router = container.sessionRouter
        // Reading aloud may be what started the service: then no audiobook player is made.
        val player = router.speech.value ?: bookPlayer(manager)
        val open =
            PendingIntent.getActivity(
                this,
                0,
                Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
                PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
            )
        session =
            MediaSession
                .Builder(this, player)
                .setCallback(SessionGate(packageName))
                .setId("moreader-audiobook")
                .setSessionActivity(open)
                .setBitmapLoader(manager.bitmapLoader())
                // The notification and Android 13+ system controls: skip back and forward next to play/pause.
                .setMediaButtonPreferences(
                    listOf(
                        CommandButton
                            .Builder(CommandButton.ICON_SKIP_BACK_15)
                            .setPlayerCommand(Player.COMMAND_SEEK_BACK)
                            .setDisplayName(getString(R.string.player_skip_back_action))
                            .setSlots(CommandButton.SLOT_BACK)
                            .build(),
                        CommandButton
                            .Builder(CommandButton.ICON_SKIP_FORWARD_30)
                            .setPlayerCommand(Player.COMMAND_SEEK_FORWARD)
                            .setDisplayName(getString(R.string.player_skip_forward_action))
                            .setSlots(CommandButton.SLOT_FORWARD)
                            .build(),
                    ),
                ).build()
        setMediaNotificationProvider(
            DefaultMediaNotificationProvider
                .Builder(this)
                .setChannelId("moreader-playback")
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
    }

    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo): MediaSession? = session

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
}

/**
 * Decides who may connect to the session ([ControllerPolicy]) and keeps outside controllers from changing
 * what is playing. Controllers that may not connect are rejected; the others get the player's commands
 * without "set media item" and "change media items" unless they are the app itself.
 */
@OptIn(UnstableApi::class)
private class SessionGate(
    private val ownPackage: String,
) : MediaSession.Callback {
    override fun onConnect(
        session: MediaSession,
        controller: MediaSession.ControllerInfo,
    ): MediaSession.ConnectionResult {
        if (!ControllerPolicy.mayConnect(controller.packageName, ownPackage, controller.isTrusted)) {
            return MediaSession.ConnectionResult.reject()
        }
        val commands =
            if (ControllerPolicy.mayChangeMedia(controller.packageName, ownPackage)) {
                MediaSession.ConnectionResult.DEFAULT_PLAYER_COMMANDS
            } else {
                MediaSession.ConnectionResult.DEFAULT_PLAYER_COMMANDS
                    .buildUpon()
                    .removeAll(Player.COMMAND_SET_MEDIA_ITEM, Player.COMMAND_CHANGE_MEDIA_ITEMS)
                    .build()
            }
        return MediaSession.ConnectionResult
            .AcceptedResultBuilder(session)
            .setAvailablePlayerCommands(commands)
            .build()
    }

    override fun onAddMediaItems(
        mediaSession: MediaSession,
        controller: MediaSession.ControllerInfo,
        mediaItems: List<MediaItem>,
    ): ListenableFuture<List<MediaItem>> =
        if (ControllerPolicy.mayChangeMedia(controller.packageName, ownPackage)) {
            super.onAddMediaItems(mediaSession, controller, mediaItems)
        } else {
            Futures.immediateFailedFuture(UnsupportedOperationException("only moreader chooses what plays"))
        }

    override fun onSetMediaItems(
        mediaSession: MediaSession,
        controller: MediaSession.ControllerInfo,
        mediaItems: List<MediaItem>,
        startIndex: Int,
        startPositionMs: Long,
    ): ListenableFuture<MediaSession.MediaItemsWithStartPosition> =
        if (ControllerPolicy.mayChangeMedia(controller.packageName, ownPackage)) {
            super.onSetMediaItems(mediaSession, controller, mediaItems, startIndex, startPositionMs)
        } else {
            Futures.immediateFailedFuture(UnsupportedOperationException("only moreader chooses what plays"))
        }
}

/**
 * What the session and its controllers see of the player: the whole book as one item, with the next
 * and previous buttons going to the next and previous chapter, and the skip buttons using the
 * intervals the listener chose.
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
        super.play()
        manager.playPressed()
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

    override fun seekToNext() = manager.nextChapter()

    override fun seekToNextMediaItem() = manager.nextChapter()

    override fun seekToPrevious() = manager.previousChapter()

    override fun seekToPreviousMediaItem() = manager.previousChapter()

    override fun seekBack() = manager.skipBack()

    override fun seekForward() = manager.skipForward()

    override fun getSeekBackIncrement(): Long = manager.skipBackMs()

    override fun getSeekForwardIncrement(): Long = manager.skipForwardMs()
}
