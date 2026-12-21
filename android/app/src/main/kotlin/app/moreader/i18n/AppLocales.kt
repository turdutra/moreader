package app.moreader.i18n

import android.app.Activity
import android.app.LocaleManager
import android.content.Context
import android.content.res.Configuration
import android.content.res.Resources
import android.os.Build
import android.os.LocaleList
import androidx.core.content.edit
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.asSharedFlow
import java.util.Locale

/** The language of the app: the phone's, or one of ours (i18n/README.md). [name] is never translated. */
enum class AppLanguage(
    val tag: String?,
    val autonym: String?,
) {
    System(null, null),
    English("en", "English"),
    Portuguese("pt-BR", "Português (Brasil)"),
    ;

    companion object {
        /** The choice for a language tag ("pt-PT" is Portuguese); null or a language we do not have is [System]. */
        fun of(tag: String?): AppLanguage {
            val language = tag?.substringBefore('-')?.lowercase()
            return entries.firstOrNull { it.tag?.substringBefore('-') == language } ?: System
        }
    }
}

/**
 * The per-app language. From Android 13 it is the system's own setting ([LocaleManager]), which also shows under the
 * app in the phone's settings and keeps itself across restarts. Older phones have no such thing: the choice is kept
 * here and applied to every context the app makes ([wrap], in `attachBaseContext`) and to the application's own
 * resources ([apply]), which notifications and background work read.
 */
object AppLocales {
    private const val PREFS = "moreader_language"
    private const val KEY = "tag"

    private val _recreate = MutableSharedFlow<Unit>(extraBufferCapacity = 1)

    /** Below Android 13: the language changed from outside a screen (a sync), so the activity must be drawn again. */
    val recreate: SharedFlow<Unit> = _recreate.asSharedFlow()

    private val platform get() = Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU

    fun current(context: Context): AppLanguage =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            val locales = context.getSystemService(LocaleManager::class.java).applicationLocales
            AppLanguage.of(locales.get(0)?.toLanguageTag())
        } else {
            AppLanguage.of(saved(context))
        }

    /** Change the language. On Android 13+ the system restarts the activities; below it, [context] is recreated. */
    fun set(
        context: Context,
        language: AppLanguage,
    ) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            context.getSystemService(LocaleManager::class.java).applicationLocales =
                language.tag?.let(LocaleList::forLanguageTags) ?: LocaleList.getEmptyLocaleList()
        } else {
            context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit { putString(KEY, language.tag) }
            apply(context.applicationContext)
            if (context is Activity) context.recreate() else _recreate.tryEmit(Unit)
        }
    }

    /** [base] in the chosen language (below Android 13; unchanged from 13, where the system does it). */
    fun wrap(base: Context): Context {
        if (platform) return base
        val locale = chosen(base) ?: return base
        Locale.setDefault(locale)
        val configuration = Configuration(base.resources.configuration)
        configuration.setLocale(locale)
        return base.createConfigurationContext(configuration)
    }

    /**
     * Put the choice on the resources of [context] itself (below Android 13). Called again after every configuration
     * change, which puts the phone's language back.
     */
    fun apply(context: Context) {
        if (platform) return
        val locale = chosen(context) ?: Resources
            .getSystem()
            .configuration.locales
            .get(0)
        Locale.setDefault(locale)
        val resources = context.resources
        val configuration = Configuration(resources.configuration)
        configuration.setLocale(locale)
        // Deprecated in favour of createConfigurationContext, which cannot change a context that already exists.
        @Suppress("DEPRECATION")
        resources.updateConfiguration(configuration, resources.displayMetrics)
    }

    private fun chosen(context: Context): Locale? = AppLanguage.of(saved(context)).tag?.let(Locale::forLanguageTag)

    private fun saved(context: Context): String? = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(KEY, null)
}
