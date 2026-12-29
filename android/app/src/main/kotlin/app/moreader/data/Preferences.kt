package app.moreader.data

import android.content.Context
import android.util.Log
import androidx.datastore.core.DataStore
import androidx.datastore.core.handlers.ReplaceFileCorruptionHandler
import androidx.datastore.preferences.core.PreferenceDataStoreFactory
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.emptyPreferences
import androidx.datastore.preferences.preferencesDataStoreFile
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.catch
import kotlinx.coroutines.flow.first
import java.io.IOException

private const val TAG = "Preferences"

/**
 * The preferences file [name] of the app. A damaged one starts over empty: without that every read of it throws, at every
 * start of the app, until the user clears the app's data with all their books. Create one per file.
 */
fun preferencesFile(
    context: Context,
    scope: CoroutineScope,
    name: String,
): DataStore<Preferences> =
    PreferenceDataStoreFactory.create(
        corruptionHandler =
            ReplaceFileCorruptionHandler { e ->
                Log.w(TAG, "the settings of $name were damaged and start over", e)
                emptyPreferences()
            },
        scope = scope,
    ) { context.preferencesDataStoreFile(name) }

/**
 * Settings that are nice to have: when the phone cannot read or write them (its storage is full, mostly), the defaults
 * count and a choice holds only for what asked for it. That is no reason to end the app, or the book that is being read.
 * Not for what must be known to be stored, such as the session's token.
 */
class ForgivingPreferences(
    private val inner: DataStore<Preferences>,
) : DataStore<Preferences> {
    override val data: Flow<Preferences> =
        inner.data.catch { e ->
            if (e !is IOException) throw e
            Log.w(TAG, "settings cannot be read, the defaults are used", e)
            emit(emptyPreferences())
        }

    override suspend fun updateData(transform: suspend (t: Preferences) -> Preferences): Preferences =
        try {
            inner.updateData(transform)
        } catch (e: IOException) {
            Log.w(TAG, "settings cannot be stored", e)
            transform(data.first())
        }
}
