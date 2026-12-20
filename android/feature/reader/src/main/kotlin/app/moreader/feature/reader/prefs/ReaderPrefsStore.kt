package app.moreader.feature.reader.prefs

import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.stringPreferencesKey
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.map
import kotlinx.serialization.SerializationException
import kotlinx.serialization.json.Json

/** Where the reader preferences live. One set per device, shared by every book. */
interface ReaderPrefsStore {
    val prefs: Flow<ReaderPrefs>

    suspend fun update(transform: (ReaderPrefs) -> ReaderPrefs)
}

/** A DataStore file holding the preferences as one JSON text. Unreadable content gives the defaults. */
class DataStoreReaderPrefsStore(
    private val dataStore: DataStore<Preferences>,
) : ReaderPrefsStore {
    override val prefs: Flow<ReaderPrefs> = dataStore.data.map { decode(it[KEY]) }

    override suspend fun update(transform: (ReaderPrefs) -> ReaderPrefs) {
        dataStore.edit { stored ->
            stored[KEY] = JSON.encodeToString(ReaderPrefs.serializer(), transform(decode(stored[KEY])).normalized())
        }
    }

    internal companion object {
        val KEY = stringPreferencesKey("reader_prefs_v1")

        // Unknown keys are ignored and missing ones take their defaults, so a later or earlier app
        // version can read what another wrote.
        val JSON =
            Json {
                ignoreUnknownKeys = true
                coerceInputValues = true
                encodeDefaults = true
            }

        fun decode(text: String?): ReaderPrefs =
            if (text == null) {
                ReaderPrefs()
            } else {
                try {
                    JSON.decodeFromString(ReaderPrefs.serializer(), text).normalized()
                } catch (_: SerializationException) {
                    ReaderPrefs()
                } catch (_: IllegalArgumentException) {
                    ReaderPrefs()
                }
            }
    }
}
