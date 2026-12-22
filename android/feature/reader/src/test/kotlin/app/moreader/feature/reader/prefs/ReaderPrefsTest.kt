package app.moreader.feature.reader.prefs

import androidx.datastore.preferences.core.PreferenceDataStoreFactory
import androidx.datastore.preferences.core.edit
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.job
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class ReaderPrefsTest {
    @get:Rule val folder = TemporaryFolder()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    @After fun tearDown() = scope.cancel()

    private fun dataStore(name: String = "reader.preferences_pb") = PreferenceDataStoreFactory.create(scope = scope) {
        folder.root.resolve(name)
    }

    @Test fun `normalizing clamps and snaps to the steps`() {
        val p = ReaderPrefs(fontPercent = 9_999, lineHeight = 0.2).normalized()
        assertEquals(ReaderPrefs.FONT_PERCENT_MAX, p.fontPercent)
        assertEquals(ReaderPrefs.LINE_HEIGHT_MIN, p.lineHeight, 0.0)
        assertEquals(130, ReaderPrefs(fontPercent = 126).normalized().fontPercent)
        assertEquals(1.3, ReaderPrefs(lineHeight = 1.2 + 0.1).normalized().lineHeight, 0.0)
        assertEquals(ReaderPrefs.DEFAULT_LINE_HEIGHT, ReaderPrefs(lineHeight = Double.NaN).normalized().lineHeight, 0.0)
        assertEquals(ReaderPrefs.FONT_PERCENT_MIN, ReaderPrefs(fontPercent = -5).normalized().fontPercent)
    }

    @Test fun `defaults are paper or night by the system, publisher fonts, paginated`() {
        val p = ReaderPrefs()
        assertEquals(ReaderTheme.Auto, p.theme)
        assertEquals(ReaderFont.Publisher, p.font)
        assertEquals(ReadingFlow.Paginated, p.flow)
        assertEquals(true, p.publisherStyles)
        assertEquals(false, p.keepScreenOn)
        assertEquals(100, p.fontPercent)
    }

    @Test fun `preferences survive a restart of the store`() =
        runBlocking {
            val wanted =
                ReaderPrefs(
                    theme = ReaderTheme.Sepia,
                    fontPercent = 130,
                    font = ReaderFont.Dyslexic,
                    lineHeight = 1.8,
                    margins = PageMargins.Wide,
                    flow = ReadingFlow.Scrolled,
                    publisherStyles = false,
                    keepScreenOn = true,
                )
            DataStoreReaderPrefsStore(dataStore()).update { wanted }
            // The first store lets go of the file only once its scope has finished: then a new one may read it.
            scope.coroutineContext.job.cancelAndJoin()
            val again = CoroutineScope(SupervisorJob() + Dispatchers.IO)
            val reread = PreferenceDataStoreFactory.create(scope = again) { folder.root.resolve("reader.preferences_pb") }
            assertEquals(wanted, DataStoreReaderPrefsStore(reread).prefs.first())
            again.cancel()
        }

    @Test fun `update changes one setting and keeps the rest`() =
        runBlocking {
            val store = DataStoreReaderPrefsStore(dataStore())
            store.update { it.copy(theme = ReaderTheme.Night) }
            store.update { it.copy(fontPercent = it.fontPercent + 20) }
            assertEquals(ReaderPrefs(theme = ReaderTheme.Night, fontPercent = 120), store.prefs.first())
        }

    @Test fun `an empty store gives the defaults`() =
        runBlocking {
            assertEquals(ReaderPrefs(), DataStoreReaderPrefsStore(dataStore()).prefs.first())
        }

    @Test fun `unreadable or out of range stored text gives usable settings`() =
        runBlocking {
            val ds = dataStore()
            val store = DataStoreReaderPrefsStore(ds)
            ds.edit { it[DataStoreReaderPrefsStore.KEY] = "not json" }
            assertEquals(ReaderPrefs(), store.prefs.first())
            ds.edit { it[DataStoreReaderPrefsStore.KEY] = """{"fontPercent":5000,"theme":"Neon","future":true}""" }
            val read = store.prefs.first()
            assertEquals(ReaderPrefs.FONT_PERCENT_MAX, read.fontPercent)
            assertEquals(ReaderTheme.Auto, read.theme) // an unknown theme falls back to the default
        }
}
