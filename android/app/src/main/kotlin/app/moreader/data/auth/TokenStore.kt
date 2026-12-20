package app.moreader.data.auth

import android.util.Base64
import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.stringPreferencesKey
import kotlinx.coroutines.flow.first
import java.security.GeneralSecurityException

/** Where the session token of each server is kept. Never plaintext on disk. */
interface TokenStore {
    suspend fun save(
        serverId: Long,
        token: String,
    )

    /** The token, or null if there is none or it cannot be decrypted any more (treated as signed out). */
    suspend fun load(serverId: Long): String?

    suspend fun clear(serverId: Long)

    suspend fun clearAll()
}

/** Tokens encrypted by a [SecretCipher] (Android Keystore in the app) inside a DataStore file. */
class EncryptedTokenStore(
    private val store: DataStore<Preferences>,
    private val cipher: SecretCipher,
) : TokenStore {
    override suspend fun save(
        serverId: Long,
        token: String,
    ) {
        val blob = cipher.encrypt(token.toByteArray(Charsets.UTF_8), aad(serverId))
        store.edit { it[key(serverId)] = Base64.encodeToString(blob, Base64.NO_WRAP) }
    }

    override suspend fun load(serverId: Long): String? {
        val encoded = store.data.first()[key(serverId)] ?: return null
        return try {
            String(cipher.decrypt(Base64.decode(encoded, Base64.NO_WRAP), aad(serverId)), Charsets.UTF_8)
        } catch (_: GeneralSecurityException) {
            // Key lost (restore on a new device, lock screen reset): the session is gone.
            clear(serverId)
            null
        } catch (_: IllegalArgumentException) {
            clear(serverId)
            null
        }
    }

    override suspend fun clear(serverId: Long) {
        store.edit { it.remove(key(serverId)) }
    }

    override suspend fun clearAll() {
        store.edit { it.clear() }
    }

    private fun key(serverId: Long) = stringPreferencesKey("token.$serverId")

    private fun aad(serverId: Long) = "moreader.token.$serverId".toByteArray(Charsets.UTF_8)
}
