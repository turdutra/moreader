package app.moreader.i18n

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import app.moreader.R
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.util.Locale

/** The choice of the app's language, on a phone with the per-app setting (Android 13+) and on an older one. */
@RunWith(RobolectricTestRunner::class)
class AppLocalesTest {
    private val context = ApplicationProvider.getApplicationContext<Context>()
    private val before = Locale.getDefault()

    @After fun tearDown() {
        Locale.setDefault(before)
    }

    @Test fun `a language tag is one of our choices`() {
        assertEquals(AppLanguage.Portuguese, AppLanguage.of("pt-BR"))
        assertEquals(AppLanguage.Portuguese, AppLanguage.of("pt-PT"))
        assertEquals(AppLanguage.English, AppLanguage.of("en-GB"))
        assertEquals(AppLanguage.System, AppLanguage.of("de"))
        assertEquals(AppLanguage.System, AppLanguage.of(null))
    }

    @Test
    @Config(sdk = [32], qualifiers = "en-rUS")
    fun `before Android 13 the choice is applied by the app, at once and to new contexts`() {
        assertEquals(AppLanguage.System, AppLocales.current(context))
        AppLocales.set(context, AppLanguage.Portuguese)
        assertEquals(AppLanguage.Portuguese, AppLocales.current(context))
        assertEquals("Cancelar", context.getString(R.string.cancel))
        assertEquals("Cancelar", AppLocales.wrap(context).getString(R.string.cancel))

        AppLocales.set(context, AppLanguage.System)
        assertEquals("Cancel", context.getString(R.string.cancel))
        assertEquals("Cancel", AppLocales.wrap(context).getString(R.string.cancel))
    }

    @Test
    @Config(qualifiers = "en-rUS")
    fun `from Android 13 the system keeps the choice`() {
        AppLocales.set(context, AppLanguage.Portuguese)
        assertEquals(AppLanguage.Portuguese, AppLocales.current(context))
        AppLocales.set(context, AppLanguage.System)
        assertEquals(AppLanguage.System, AppLocales.current(context))
    }
}
