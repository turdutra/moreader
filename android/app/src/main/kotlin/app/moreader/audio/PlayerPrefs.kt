package app.moreader.audio

import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.booleanPreferencesKey
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.floatPreferencesKey
import androidx.datastore.preferences.core.intPreferencesKey
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map

/**
 * What the listener chose once for every book: the skip buttons, what the headset's buttons do, and [speed], the last one
 * chosen, which a new book starts with (each book then keeps its own, [app.moreader.data.db.PlayerBookEntity]).
 */
data class PlayerPrefs(
    val speed: Float = 1f,
    val skipBackS: Int = PlayerChoices.DEFAULT_BACK,
    val skipForwardS: Int = PlayerChoices.DEFAULT_FORWARD,
    val rewindAfterPause: Boolean = true,
    /** "Next" and "previous" of the headset, the car and the notification change chapter instead of skipping seconds. */
    val chapterButtons: Boolean = false,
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
                rewindAfterPause = it[REWIND] ?: true,
                chapterButtons = it[CHAPTER_BUTTONS] ?: false,
            )
        }

    suspend fun load(): PlayerPrefs = flow.first()

    suspend fun saveSpeed(speed: Float) = store.edit { it[SPEED] = speed }

    suspend fun saveRewind(on: Boolean) = store.edit { it[REWIND] = on }

    suspend fun saveChapterButtons(on: Boolean) = store.edit { it[CHAPTER_BUTTONS] = on }

    suspend fun saveSkip(
        back: Int,
        forward: Int,
    ) = store.edit {
        it[BACK] = back
        it[FORWARD] = forward
    }

    private companion object {
        val SPEED = floatPreferencesKey("speed")
        val REWIND = booleanPreferencesKey("rewind_after_pause")
        val CHAPTER_BUTTONS = booleanPreferencesKey("chapter_buttons")
        val BACK = intPreferencesKey("skip_back_s")
        val FORWARD = intPreferencesKey("skip_forward_s")
    }
}
