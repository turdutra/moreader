package app.moreader.ui.library

import android.content.Context
import app.moreader.data.model.ItemKind

/** The three views of the Library tab (ADR 0023). */
enum class LibraryView { Books, Series, Folders }

/** What one view is filtered by. The chips filter books; each view applies them to what it lists. */
data class ViewFilter(
    val query: String = "",
    val kind: ItemKind? = null,
    val showHidden: Boolean = false,
    /** The books on this phone only (the Books view; ADR 0024). */
    val onPhone: Boolean = false,
)

/** After a restart only the last view comes back; the filters live as long as the app. */
interface LibraryViewStore {
    fun lastView(): LibraryView

    fun remember(view: LibraryView)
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

    private companion object {
        const val KEY = "view"
    }
}

/** No memory (tests and previews). */
class VolatileViewStore(
    private var view: LibraryView = LibraryView.Books,
) : LibraryViewStore {
    override fun lastView(): LibraryView = view

    override fun remember(view: LibraryView) {
        this.view = view
    }
}
