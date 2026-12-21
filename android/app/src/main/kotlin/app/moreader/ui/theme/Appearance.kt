package app.moreader.ui.theme

import android.content.Context
import androidx.core.content.edit
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/** Light or dark, or as the phone says. [wire] is the server's value (ADR 0025). */
enum class AppAppearance(
    val wire: String,
) {
    System("system"),
    Light("light"),
    Dark("dark"),
    ;

    fun isDark(systemDark: Boolean): Boolean =
        when (this) {
            System -> systemDark
            Light -> false
            Dark -> true
        }

    companion object {
        fun of(wire: String?): AppAppearance = entries.firstOrNull { it.wire == wire } ?: System
    }
}

/** The appearance in use on this device. Read synchronously, so that the first frame is already right. */
class AppearanceStore(
    context: Context,
) {
    private val prefs = context.getSharedPreferences("moreader_appearance", Context.MODE_PRIVATE)
    private val _state = MutableStateFlow(AppAppearance.of(prefs.getString(KEY, null)))
    val state: StateFlow<AppAppearance> = _state.asStateFlow()

    fun set(appearance: AppAppearance) {
        prefs.edit { putString(KEY, appearance.wire) }
        _state.value = appearance
    }

    private companion object {
        const val KEY = "appearance"
    }
}
