package app.moreader.ui.library

import android.content.Context

/** The three views of the Library tab (ADR 0023). */
enum class LibraryView { Books, Series, Folders }

/** After a restart only the last view comes back; a filter that was only applied lives as long as the app. */
interface LibraryViewStore {
    fun lastView(): LibraryView

    fun remember(view: LibraryView)

    /** Whether "On this phone" is part of the default filter. It is this device's and stays here. */
    fun onPhoneByDefault(): Boolean

    fun setOnPhoneByDefault(value: Boolean)
}

class PreferencesViewStore(
    context: Context,
) : LibraryViewStore {
    private val preferences = context.applicationContext.getSharedPreferences("library", Context.MODE_PRIVATE)

    override fun lastView(): LibraryView =
        LibraryView.entries.firstOrNull { it.name == preferences.getString(KEY, null) } ?: LibraryView.Books

    override fun remember(view: LibraryView) {
        preferences.edit().putString(KEY, view.name).apply()
    }

    override fun onPhoneByDefault(): Boolean = preferences.getBoolean(ON_PHONE, false)

    override fun setOnPhoneByDefault(value: Boolean) {
        preferences.edit().putBoolean(ON_PHONE, value).apply()
    }

    private companion object {
        const val KEY = "view"
        const val ON_PHONE = "on_phone_by_default"
    }
}

/** No memory (tests and previews). */
class VolatileViewStore(
    private var view: LibraryView = LibraryView.Books,
    private var onPhone: Boolean = false,
) : LibraryViewStore {
    override fun lastView(): LibraryView = view

    override fun remember(view: LibraryView) {
        this.view = view
    }

    override fun onPhoneByDefault(): Boolean = onPhone

    override fun setOnPhoneByDefault(value: Boolean) {
        onPhone = value
    }
}
