package app.moreader.comic

import androidx.datastore.preferences.core.PreferenceDataStoreFactory
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.stringPreferencesKey
import app.moreader.data.model.ReadingDirection
import app.moreader.feature.comic.ComicSettings
import app.moreader.feature.comic.PageFit
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import app.moreader.feature.comic.ReadingDirection as ReaderDirection

/** The settings of ADR 0039 slice 8: kept per series, with a default for all comics. */
@RunWith(RobolectricTestRunner::class)
class ComicViewSettingsTest {
    @get:Rule val folder = TemporaryFolder()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private val data by lazy {
        PreferenceDataStoreFactory.create(scope = scope) { folder.newFile("s.preferences_pb").also { it.delete() } }
    }

    @After fun tearDown() = scope.cancel()

    @Test fun `what was chosen before these settings is read with them off`() =
        runBlocking {
            data.edit {
                it[stringPreferencesKey("series-5")] =
                    """{"direction":"RTL","layout":"SINGLE","fit":"WIDTH","theme":"SEPIA",""" +
                    """"keepScreenOn":false,"volumeKeys":true,"coverAlone":false}"""
            }
            val own = ComicSettingsStore(data).load("series-5")!!
            assertEquals(PageFit.WIDTH, own.fit)
            assertFalse(own.cutMargins || own.splitWide || own.grey)
            assertEquals(100 to 0, own.brightness to own.warmth)
        }

    @Test fun `the default for all comics is what a series starts with, but not one that was set up`() =
        runBlocking {
            val store = ComicSettingsStore(data)
            assertEquals(ComicSettings(), store.start(null))
            store.save("series-5", ComicSettings(fit = PageFit.HEIGHT))
            val all =
                ComicSettings(
                    direction = ReaderDirection.RTL,
                    cutMargins = true,
                    splitWide = true,
                    brightness = 70,
                    warmth = 40,
                    grey = true,
                )
            store.saveDefault(all)
            assertEquals(all, store.start(null))
            // A book that says how it is read keeps that.
            assertEquals(all.copy(direction = ReaderDirection.LTR), store.start(ReadingDirection.Ltr))
            assertEquals(all.copy(direction = ReaderDirection.WEBTOON), store.start(ReadingDirection.Webtoon))
            assertEquals(PageFit.HEIGHT, store.load("series-5")!!.fit)
        }
}
