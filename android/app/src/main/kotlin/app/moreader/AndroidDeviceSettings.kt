package app.moreader

import android.content.Context
import app.moreader.data.account.DeviceSettings
import app.moreader.data.lang.LanguagePrefs
import app.moreader.i18n.AppLanguage
import app.moreader.i18n.AppLocales
import app.moreader.ui.theme.AppAppearance
import app.moreader.ui.theme.AppearanceStore
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** The account's settings on this phone (ADR 0025). */
class AndroidDeviceSettings(
    private val context: Context,
    private val appearance: AppearanceStore,
    private val languagePrefs: () -> LanguagePrefs,
) : DeviceSettings {
    override suspend fun language(value: String) =
        withContext(Dispatchers.Main.immediate) {
            val wanted = AppLanguage.of(value)
            if (AppLocales.current(context) != wanted) AppLocales.set(context, wanted)
        }

    override suspend fun appearance(value: String) = appearance.set(AppAppearance.of(value))

    override suspend fun translationTarget(code: String) = languagePrefs().setTarget(code)
}
