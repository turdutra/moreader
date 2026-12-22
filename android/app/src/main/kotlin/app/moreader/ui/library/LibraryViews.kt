package app.moreader.ui.library

import android.content.Context

/** The three views of the Library tab (ADR 0023). */
enum class LibraryView { Books, Series, Folders }

/** After a restart only the last view comes back; a filter that was only applied lives as long as the app. */
interface LibraryViewStore {
    fun lastView(): LibraryView

    fun remember(view: LibraryView)

    /** Whether "On this phone" is part of the default filter of [account]. It is this device's and stays here. */
    fun onPhoneByDefault(account: String): Boolean

    fun setOnPhoneByDefault(
        account: String,
        value: Boolean,
    )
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

    override fun onPhoneByDefault(account: String): Boolean {
        // What was kept before it was kept by account is the signed-in one's.
        if (preferences.contains(ON_PHONE)) {
            val old = preferences.getBoolean(ON_PHONE, false)
            preferences
                .edit()
                .putBoolean(key(account), old)
                .remove(ON_PHONE)
                .apply()
        }
        return preferences.getBoolean(key(account), false)
    }

    override fun setOnPhoneByDefault(
        account: String,
        value: Boolean,
    ) {
        preferences.edit().putBoolean(key(account), value).apply()
    }

    private fun key(account: String) = "$ON_PHONE:$account"

    private companion object {
        const val KEY = "view"
        const val ON_PHONE = "on_phone_by_default"
    }
}

/** No memory (tests and previews). */
class VolatileViewStore(
    private var view: LibraryView = LibraryView.Books,
) : LibraryViewStore {
    private val onPhone = mutableSetOf<String>()

    override fun lastView(): LibraryView = view

    override fun remember(view: LibraryView) {
        this.view = view
    }

    override fun onPhoneByDefault(account: String): Boolean = account in onPhone

    override fun setOnPhoneByDefault(
        account: String,
        value: Boolean,
    ) {
        if (value) onPhone += account else onPhone -= account
    }
}
