package app.moreader.audio

import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.floatPreferencesKey
import androidx.datastore.preferences.core.intPreferencesKey
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map

/** What the listener chose once for every book: speed and the skip buttons. */
data class PlayerPrefs(
    val speed: Float = 1f,
    val skipBackS: Int = PlayerChoices.DEFAULT_BACK,
    val skipForwardS: Int = PlayerChoices.DEFAULT_FORWARD,
)

class PlayerPrefsStore(
    private val store: DataStore<Preferences>,
) {
    val flow: Flow<PlayerPrefs> =
        store.data.map {
            PlayerPrefs(
                speed = it[SPEED]?.takeIf { s -> s in PlayerChoices.SPEEDS } ?: 1f,
                skipBackS = it[BACK]?.takeIf { s -> s in 5..120 } ?: PlayerChoices.DEFAULT_BACK,
                skipForwardS = it[FORWARD]?.takeIf { s -> s in 5..120 } ?: PlayerChoices.DEFAULT_FORWARD,
            )
        }

    suspend fun load(): PlayerPrefs = flow.first()

    suspend fun saveSpeed(speed: Float) = store.edit { it[SPEED] = speed }

    suspend fun saveSkip(
        back: Int,
        forward: Int,
    ) = store.edit {
        it[BACK] = back
        it[FORWARD] = forward
    }

    private companion object {
        val SPEED = floatPreferencesKey("speed")
        val BACK = intPreferencesKey("skip_back_s")
        val FORWARD = intPreferencesKey("skip_forward_s")
    }
}
