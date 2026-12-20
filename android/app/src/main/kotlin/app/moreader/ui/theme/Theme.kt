package app.moreader.ui.theme

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable

/** Dynamic colour is off on purpose: the brand colours must show on every phone. */
@Composable
fun MoreaderTheme(
    darkTheme: Boolean = isSystemInDarkTheme(),
    content: @Composable () -> Unit,
) {
    MaterialTheme(
        colorScheme = if (darkTheme) MoreaderDarkColors else MoreaderLightColors,
        content = content,
    )
}
