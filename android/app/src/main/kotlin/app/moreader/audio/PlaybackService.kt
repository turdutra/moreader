package app.moreader.audio

import android.app.PendingIntent
import android.content.Intent
import androidx.annotation.OptIn
import androidx.media3.common.ForwardingPlayer
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.session.CommandButton
import androidx.media3.session.DefaultMediaNotificationProvider
import androidx.media3.session.MediaSession
import androidx.media3.session.MediaSessionService
import app.moreader.MainActivity
import app.moreader.MoreaderApplication
import app.moreader.R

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

    override fun onCreate() {
        super.onCreate()
        val manager = (application as MoreaderApplication).container.playback
        val player = BookPlayer(manager.player(), manager)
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
    }

    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo): MediaSession? = session

    override fun onTaskRemoved(rootIntent: Intent?) {
        // Swiped away from the recents while paused: nothing left to show. While playing it keeps going.
        if (!isPlaybackOngoing) pauseAllPlayersAndStopSelf()
    }

    override fun onDestroy() {
        // The player outlives the service (the manager releases it on close); only the session goes.
        session?.release()
        session = null
        super.onDestroy()
    }
}

/**
 * What the session and its controllers see of the player: the whole book as one item, with the next
 * and previous buttons going to the next and previous chapter, and the skip buttons using the
 * intervals the listener chose.
 */
@OptIn(UnstableApi::class)
private class BookPlayer(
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

    override fun seekToNext() = manager.nextChapter()

    override fun seekToNextMediaItem() = manager.nextChapter()

    override fun seekToPrevious() = manager.previousChapter()

    override fun seekToPreviousMediaItem() = manager.previousChapter()

    override fun seekBack() = manager.skipBack()

    override fun seekForward() = manager.skipForward()

    override fun getSeekBackIncrement(): Long = manager.skipBackMs()

    override fun getSeekForwardIncrement(): Long = manager.skipForwardMs()
}
