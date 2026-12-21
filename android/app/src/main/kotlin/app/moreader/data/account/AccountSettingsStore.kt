package app.moreader.data.account

import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.MutablePreferences
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.stringPreferencesKey
import app.moreader.data.api.AccountSettingsDto
import app.moreader.data.api.ApiJson
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.withContext

/** The app's language (`system`, `en`, `pt-BR`) and appearance on this device before the first-login setup. */
data class SetupOriginals(
    val language: String,
    val appearance: String,
)

/** The last known settings of the signed-in account (ADR 0025), so that they are there offline. */
class AccountSettingsStore(
    private val store: DataStore<Preferences>,
) {
    // DataStore runs the transform of an edit on the caller's dispatcher. Off the main thread, so that an edit does
    // not depend on it (a view model's edit must not hold up everyone else's while the main thread is busy).
    private suspend fun edit(transform: (MutablePreferences) -> Unit): Preferences =
        withContext(Dispatchers.IO) { store.edit { transform(it) } }

    private fun key(
        serverId: Long,
        userId: Long,
    ) = stringPreferencesKey("$serverId:$userId")

    fun observe(
        serverId: Long,
        userId: Long,
    ): Flow<AccountSettingsDto?> =
        store.data
            .map { prefs ->
                prefs[key(serverId, userId)]?.let {
                    runCatching { ApiJson.decodeFromString(AccountSettingsDto.serializer(), it) }.getOrNull()
                }
            }.distinctUntilChanged()

    suspend fun get(
        serverId: Long,
        userId: Long,
    ): AccountSettingsDto? = observe(serverId, userId).first()

    suspend fun put(
        serverId: Long,
        userId: Long,
        settings: AccountSettingsDto,
    ) {
        edit { it[key(serverId, userId)] = ApiJson.encodeToString(AccountSettingsDto.serializer(), settings) }
    }

    private fun originalsKey(
        serverId: Long,
        userId: Long,
    ) = stringPreferencesKey("before-setup:$serverId:$userId")

    /** Keeps [now] unless something is kept already (the app was closed during the setup); returns what is kept. */
    suspend fun keepOriginals(
        serverId: Long,
        userId: Long,
        now: SetupOriginals,
    ): SetupOriginals {
        val key = originalsKey(serverId, userId)
        val kept = edit { if (key !in it) it[key] = "${now.language}|${now.appearance}" }[key].orEmpty()
        return SetupOriginals(kept.substringBefore('|'), kept.substringAfter('|'))
    }

    suspend fun forgetOriginals(
        serverId: Long,
        userId: Long,
    ) {
        edit { it.remove(originalsKey(serverId, userId)) }
    }

    /** Sign-out: the next sign-in asks the server again and applies what it says. */
    suspend fun clear() {
        edit { it.clear() }
    }
}
