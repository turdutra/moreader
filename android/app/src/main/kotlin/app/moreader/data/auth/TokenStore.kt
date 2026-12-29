package app.moreader.data.auth

import android.util.Base64
import android.util.Log
import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.booleanPreferencesKey
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.stringPreferencesKey
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import java.security.GeneralSecurityException
import java.security.ProviderException

/** Where the session token of each server is kept. Never plaintext on disk. */
interface TokenStore {
    suspend fun save(
        serverId: Long,
        token: String,
    )

    /** The token, or null if there is none or it cannot be decrypted (treated as signed out). */
    suspend fun load(serverId: Long): String?

    /**
     * Whether [clear] took the token of [serverId] and none was saved since. A sign-out that was cut short is told by it
     * from a token that got lost (a damaged file, a key that is gone): only the first may cost the user their data.
     */
    suspend fun cleared(serverId: Long): Boolean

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
        store.edit {
            it[key(serverId)] = Base64.encodeToString(blob, Base64.NO_WRAP)
            it.remove(clearedKey(serverId))
        }
    }

    override suspend fun load(serverId: Long): String? {
        val encoded = store.data.first()[key(serverId)] ?: return null
        for (attempt in 1..ATTEMPTS) {
            try {
                return String(cipher.decrypt(Base64.decode(encoded, Base64.NO_WRAP), aad(serverId)), Charsets.UTF_8)
            } catch (e: GeneralSecurityException) {
                Log.w(TAG, "The stored session cannot be read (attempt $attempt)", e)
            } catch (e: ProviderException) {
                Log.w(TAG, "The Keystore does not answer (attempt $attempt)", e)
            } catch (e: IllegalArgumentException) {
                Log.w(TAG, "The stored session is damaged", e)
                break
            }
            // The Keystore is a service of the phone, and now and then it is only busy or starting.
            if (attempt < ATTEMPTS) delay(RETRY_MS)
        }
        // The key may be lost (then only signing in again helps) or just not to be had now: the entry stays, so that the
        // next start can try again, until the next sign-in replaces it.
        return null
    }

    override suspend fun cleared(serverId: Long): Boolean = store.data.first()[clearedKey(serverId)] == true

    override suspend fun clear(serverId: Long) {
        store.edit {
            it.remove(key(serverId))
            it[clearedKey(serverId)] = true
        }
    }

    override suspend fun clearAll() {
        store.edit { it.clear() }
    }

    private fun key(serverId: Long) = stringPreferencesKey("token.$serverId")

    private fun clearedKey(serverId: Long) = booleanPreferencesKey("cleared.$serverId")

    private fun aad(serverId: Long) = "moreader.token.$serverId".toByteArray(Charsets.UTF_8)

    private companion object {
        const val TAG = "TokenStore"
        const val ATTEMPTS = 3
        const val RETRY_MS = 200L
    }
}
