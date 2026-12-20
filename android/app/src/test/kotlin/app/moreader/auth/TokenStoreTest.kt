package app.moreader.auth

import android.content.Context
import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.PreferenceDataStoreFactory
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.test.core.app.ApplicationProvider
import app.moreader.data.auth.EncryptedTokenStore
import app.moreader.data.auth.SecretCipher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.runTest
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import java.io.File
import java.security.GeneralSecurityException

/** Not secure: it only has to behave like a cipher (random-looking output, AAD-bound, can fail). */
class FakeCipher : SecretCipher {
    var failDecrypt = false

    override fun encrypt(
        plain: ByteArray,
        associatedData: ByteArray,
    ) = (associatedData + byteArrayOf(0) + plain).map { (it.toInt() xor 0x5A).toByte() }.toByteArray()

    override fun decrypt(
        blob: ByteArray,
        associatedData: ByteArray,
    ): ByteArray {
        if (failDecrypt) throw GeneralSecurityException("key lost")
        val plain = blob.map { (it.toInt() xor 0x5A).toByte() }.toByteArray()
        val prefix = associatedData + byteArrayOf(0)
        if (!plain.take(prefix.size).toByteArray().contentEquals(prefix)) throw GeneralSecurityException("aad mismatch")
        return plain.copyOfRange(prefix.size, plain.size)
    }
}

@RunWith(RobolectricTestRunner::class)
class TokenStoreTest {
    private lateinit var file: File
    private lateinit var scope: CoroutineScope
    private val cipher = FakeCipher()

    private lateinit var dataStore: DataStore<Preferences>

    private fun store() = EncryptedTokenStore(dataStore, cipher)

    @Before fun setUp() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        file = File(context.cacheDir, "tokens-${System.nanoTime()}.preferences_pb")
        scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
        dataStore = PreferenceDataStoreFactory.create(scope = scope) { file }
    }

    @After fun tearDown() {
        scope.cancel()
        file.delete()
    }

    @Test fun `a saved token comes back`() =
        runTest {
            val tokens = store()
            tokens.save(1, "tok-abc")
            assertEquals("tok-abc", tokens.load(1))
            assertNull(tokens.load(2))
        }

    @Test fun `the token is not on disk in plaintext`() =
        runTest {
            store().save(1, "tok-abcdefghijkl")
            val bytes = file.readBytes()
            assertFalse(String(bytes, Charsets.ISO_8859_1).contains("tok-abcdefghijkl"))
        }

    @Test fun `clear removes only that server`() =
        runTest {
            val tokens = store()
            tokens.save(1, "one")
            tokens.save(2, "two")
            tokens.clear(1)
            assertNull(tokens.load(1))
            assertEquals("two", tokens.load(2))
            tokens.clearAll()
            assertNull(tokens.load(2))
        }

    @Test fun `a token cannot be moved to another server's slot`() =
        runTest {
            val tokens = store()
            tokens.save(1, "one")
            // Copy server 1's stored value under server 2's key.
            val value = dataStore.data.first()[stringPreferencesKey("token.1")]!!
            dataStore.edit { it[stringPreferencesKey("token.2")] = value }
            assertNull("AAD binds the ciphertext to its server", tokens.load(2))
        }

    @Test fun `an unusable key means signed out, and the stale entry is dropped`() =
        runTest {
            val tokens = store()
            tokens.save(1, "one")
            cipher.failDecrypt = true
            assertNull(tokens.load(1))
            cipher.failDecrypt = false
            assertNull("the unreadable entry was removed", tokens.load(1))
        }
}
