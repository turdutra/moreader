package app.moreader.data.account

import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.stringPreferencesKey
import app.moreader.data.api.AccountSettingsDto
import app.moreader.data.api.ApiJson
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map

/** The last known settings of the signed-in account (ADR 0025), so that they are there offline. */
class AccountSettingsStore(
    private val store: DataStore<Preferences>,
) {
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
        store.edit { it[key(serverId, userId)] = ApiJson.encodeToString(AccountSettingsDto.serializer(), settings) }
    }

    /** Sign-out: the next sign-in asks the server again and applies what it says. */
    suspend fun clear() {
        store.edit { it.clear() }
    }
}
