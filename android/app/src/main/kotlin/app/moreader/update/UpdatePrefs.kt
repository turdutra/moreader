package app.moreader.update

import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.booleanPreferencesKey
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.longPreferencesKey
import androidx.datastore.preferences.core.stringPreferencesKey
import kotlinx.coroutines.flow.first
import java.io.IOException

/** What the updater remembers on this device. */
class UpdatePrefs(
    private val store: DataStore<Preferences>,
) {
    /** When GitHub last answered, in milliseconds since 1970; 0: never. */
    suspend fun lastCheck(): Long = read()?.get(LAST_CHECK) ?: 0

    /** The version the user answered "Later" to. */
    suspend fun skippedVersion(): String? = read()?.get(SKIPPED)

    /** An installation waits for the user to allow it: offer it again, even after the process was killed. */
    suspend fun resumeInstall(): Boolean = read()?.get(RESUME) ?: false

    /** The newest version GitHub told of that was newer than the one running; null: none. */
    suspend fun availableVersion(): String? = read()?.get(AVAILABLE)

    suspend fun setAvailableVersion(version: String?) =
        write { if (version == null) it.remove(AVAILABLE) else it[AVAILABLE] = version }

    suspend fun setLastCheck(millis: Long) = write { it[LAST_CHECK] = millis }

    suspend fun skip(version: String) = write { it[SKIPPED] = version }

    suspend fun setResumeInstall(resume: Boolean) = write { it[RESUME] = resume }

    private suspend fun read(): Preferences? =
        try {
            store.data.first()
        } catch (_: IOException) {
            null
        }

    private suspend fun write(change: (androidx.datastore.preferences.core.MutablePreferences) -> Unit) {
        try {
            store.edit { change(it) }
        } catch (_: IOException) {
            // Not remembered: the worst is being asked again.
        }
    }

    private companion object {
        val LAST_CHECK = longPreferencesKey("last_check")
        val AVAILABLE = stringPreferencesKey("available_version")
        val SKIPPED = stringPreferencesKey("skipped_version")
        val RESUME = booleanPreferencesKey("resume_install")
    }
}
