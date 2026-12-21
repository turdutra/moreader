package app.moreader.data.lang

import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.floatPreferencesKey
import androidx.datastore.preferences.core.stringPreferencesKey
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import java.util.Locale

/** What the user translates into, and how fast books are read aloud (device settings, like the reader's look). */
class LanguagePrefs(
    private val store: DataStore<Preferences>,
    /** Until the user chooses: the language of the phone. */
    private val fallback: () -> String = { Locale.getDefault().language },
) {
    private val key = stringPreferencesKey("translate_to")
    private val speed = floatPreferencesKey("speech_speed")

    val target: Flow<String> = store.data.map { it[key] ?: primaryLanguage(fallback()) ?: "en" }

    suspend fun target(): String = target.first()

    suspend fun setTarget(language: String) {
        store.edit { it[key] = language }
    }

    /** The speed of reading aloud. */
    suspend fun speechSpeed(): Float = store.data.first()[speed] ?: 1f

    suspend fun setSpeechSpeed(value: Float) {
        store.edit { it[speed] = value }
    }
}
