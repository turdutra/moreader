package app.moreader.ui.lang

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.i18n.AppLanguage
import app.moreader.i18n.AppLocales

/** "App language: System / English / Português (Brasil)", at the top of the Languages screen. */
@Composable
internal fun AppLanguageRow(onChosen: (AppLanguage) -> Unit = {}) {
    val context = LocalContext.current
    var open by remember { mutableStateOf(false) }
    var current by remember { mutableStateOf(AppLocales.current(context)) }
    Row(
        Modifier.fillMaxWidth().padding(16.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(stringResource(R.string.languages_app_language), Modifier.weight(1f))
        Box {
            OutlinedButton(onClick = { open = true }, modifier = Modifier.testTag(LanguagesTags.APP_LANGUAGE)) {
                Text(current.label())
            }
            DropdownMenu(open, onDismissRequest = { open = false }) {
                for (language in AppLanguage.entries) {
                    DropdownMenuItem(
                        text = { Text(language.label()) },
                        onClick = {
                            open = false
                            current = language
                            onChosen(language)
                            AppLocales.set(context, language)
                        },
                    )
                }
            }
        }
    }
}

@Composable
private fun AppLanguage.label(): String = autonym ?: stringResource(R.string.languages_app_system)
