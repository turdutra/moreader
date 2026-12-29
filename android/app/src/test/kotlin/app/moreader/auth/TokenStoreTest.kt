package app.moreader.auth

import android.content.Context
import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.PreferenceDataStoreFactory
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.datastore.preferences.preferencesDataStoreFile
import androidx.test.core.app.ApplicationProvider
import app.moreader.data.auth.EncryptedTokenStore
import app.moreader.data.auth.SecretCipher
import app.moreader.data.preferencesFile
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
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import java.io.File
import java.security.GeneralSecurityException

/** Not secure: it only has to behave like a cipher (random-looking output, AAD-bound, can fail). */
class FakeCipher : SecretCipher {
    var failDecrypt = false

    /** This many calls fail before one works. */
    var busyFor = 0

    override fun encrypt(
        plain: ByteArray,
        associatedData: ByteArray,
    ) = (associatedData + byteArrayOf(0) + plain).map { (it.toInt() xor 0x5A).toByte() }.toByteArray()

    override fun decrypt(
        blob: ByteArray,
        associatedData: ByteArray,
    ): ByteArray {
        if (failDecrypt) throw GeneralSecurityException("key lost")
        if (busyFor-- > 0) throw java.security.ProviderException("busy")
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

    @Test fun `an unusable key means signed out for now, and the entry stays until it is replaced`() =
        runTest {
            val tokens = store()
            tokens.save(1, "one")
            cipher.failDecrypt = true
            assertNull(tokens.load(1))
            assertFalse("nobody signed out", tokens.cleared(1))
            cipher.failDecrypt = false
            assertEquals("the key was only out of reach", "one", tokens.load(1))
            tokens.save(1, "two")
            assertEquals("two", tokens.load(1))
            tokens.clear(1)
            assertTrue(tokens.cleared(1))
            tokens.save(1, "three")
            assertFalse(tokens.cleared(1))
        }

    @Test fun `a token lost with its file is not taken for a sign-out`() =
        runTest {
            val context = ApplicationProvider.getApplicationContext<Context>()
            context.preferencesDataStoreFile("damaged_tokens").apply {
                parentFile!!.mkdirs()
                writeBytes(ByteArray(64) { 0xff.toByte() })
            }
            val tokens = EncryptedTokenStore(preferencesFile(context, scope, "damaged_tokens"), cipher)
            assertNull(tokens.load(1))
            assertFalse(tokens.cleared(1))
            tokens.save(1, "again")
            assertEquals("again", tokens.load(1))
        }

    @Test fun `a Keystore that does not answer at once is asked again`() =
        runTest {
            val tokens = store()
            tokens.save(1, "one")
            cipher.busyFor = 2
            assertEquals("one", tokens.load(1))
        }
}
