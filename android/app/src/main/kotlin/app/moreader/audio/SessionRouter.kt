package app.moreader.audio

import androidx.media3.common.Player
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * The one media session is shared between the audiobook player and reading aloud (ADR 0020): this says whose turn it
 * is. While [speech] is set the session shows that player, otherwise the audiobook's.
 */
class SessionRouter(
    /** Makes sure the service (and with it the session and its notification) is running. */
    private val startService: () -> Unit,
    /** Stops the service when neither player has anything to show. */
    private val stopService: () -> Unit,
    private val audiobookLoaded: () -> Boolean,
) {
    private val _speech = MutableStateFlow<Player?>(null)
    val speech: StateFlow<Player?> = _speech.asStateFlow()

    val speaking: Boolean get() = _speech.value != null

    /** Reading aloud takes the session. */
    fun attach(player: Player) {
        _speech.value = player
        startService()
    }

    /** Gives the session back, if [player] still has it. */
    fun detach(player: Player) {
        if (_speech.value !== player) return
        _speech.value = null
        if (!audiobookLoaded()) stopService()
    }
}
