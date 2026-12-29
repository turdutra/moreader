package app.moreader.data

import android.content.Context
import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.emptyPreferences
import androidx.datastore.preferences.core.intPreferencesKey
import androidx.datastore.preferences.preferencesDataStoreFile
import androidx.test.core.app.ApplicationProvider
import app.moreader.support.PlainTestApplication
import app.moreader.support.expectThrows
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.IOException

/** Settings files that are damaged, and a phone that cannot read or write them, do not end the app. */
@Config(application = PlainTestApplication::class)
@RunWith(RobolectricTestRunner::class)
class PreferencesTest {
    private val context: Context = ApplicationProvider.getApplicationContext()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val key = intPreferencesKey("n")

    @After fun tearDown() = scope.cancel()

    @Test fun `a damaged file starts over empty and takes new values`() =
        runBlocking {
            context.preferencesDataStoreFile("damaged").apply {
                parentFile!!.mkdirs()
                writeBytes(ByteArray(64) { 0xff.toByte() })
            }
            val store = preferencesFile(context, scope, "damaged")
            assertEquals(emptyPreferences(), store.data.first())
            store.edit { it[key] = 3 }
            assertEquals(3, store.data.first()[key])
        }

    /** A phone whose storage fails. */
    private class Failing(
        private val error: Exception,
    ) : DataStore<Preferences> {
        override val data: Flow<Preferences> = flow { throw error }

        override suspend fun updateData(transform: suspend (t: Preferences) -> Preferences): Preferences = throw error
    }

    @Test fun `settings that cannot be read or stored are the defaults, and a choice counts for who made it`() =
        runBlocking {
            val store = ForgivingPreferences(Failing(IOException("no space left")))
            assertNull(store.data.first()[key])
            assertEquals(5, store.edit { it[key] = 5 }[key])
        }

    @Test fun `any other failure is not hidden`() =
        runBlocking {
            val store = ForgivingPreferences(Failing(IllegalStateException("a mistake of ours")))
            expectThrows<IllegalStateException> { store.data.first() }
            expectThrows<IllegalStateException> { store.edit { it[key] = 5 } }
            Unit
        }
}
