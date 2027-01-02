package app.moreader.data.lang

import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.booleanPreferencesKey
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

    /** The voice of reading aloud for books in [language]; null is the phone's default. */
    suspend fun speechVoice(language: String?): String? = store.data.first()[voiceKey(language)]

    suspend fun setSpeechVoice(
        language: String?,
        id: String?,
    ) {
        store.edit { if (id == null) it.remove(voiceKey(language)) else it[voiceKey(language)] = id }
    }

    private fun voiceKey(language: String?) = stringPreferencesKey("speech_voice_" + primaryLanguage(language.orEmpty()).orEmpty())

    private val speechOffered = booleanPreferencesKey("speech_server")

    /** Whether the server had a speech server when it was last asked. */
    suspend fun speechOffered(): Boolean = store.data.first()[speechOffered] ?: false

    suspend fun setSpeechOffered(value: Boolean) {
        store.edit { it[speechOffered] = value }
    }
}
