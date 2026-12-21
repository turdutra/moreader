package app.moreader.ui.theme

import android.content.res.Configuration
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalConfiguration

/**
 * Dynamic colour is off on purpose: the brand colours must show on every phone. [darkTheme] may differ from the
 * phone's (the Appearance setting): everything below that asks `isSystemInDarkTheme()`, the readers too, is told
 * [darkTheme].
 */
@Composable
fun MoreaderTheme(
    darkTheme: Boolean = isSystemInDarkTheme(),
    content: @Composable () -> Unit,
) {
    val configuration = LocalConfiguration.current
    val themed =
        remember(configuration, darkTheme) {
            Configuration(configuration).apply {
                val night = if (darkTheme) Configuration.UI_MODE_NIGHT_YES else Configuration.UI_MODE_NIGHT_NO
                uiMode = (uiMode and Configuration.UI_MODE_NIGHT_MASK.inv()) or night
            }
        }
    CompositionLocalProvider(LocalConfiguration provides themed) {
        MaterialTheme(
            colorScheme = if (darkTheme) MoreaderDarkColors else MoreaderLightColors,
            content = content,
        )
    }
}
