package app.moreader.ui.setup

import android.text.format.Formatter
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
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
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.i18n.AppLanguage
import app.moreader.ui.lang.languageName
import app.moreader.ui.theme.AppAppearance

object SetupTags {
    const val SCREEN = "setup"
    const val TARGET = "setup-target"

    fun dictionary(language: String) = "setup-dictionary-$language"
}

data class SetupActions(
    val onLanguage: (AppLanguage) -> Unit,
    val onAppearance: (AppAppearance) -> Unit,
    val onTarget: (String) -> Unit,
    val onDictionary: (String) -> Unit,
    val onContinue: () -> Unit,
    val onSkip: () -> Unit,
)

/** The one screen of the first-login setup (ADR 0025). */
@Composable
fun SetupScreen(
    state: SetupState,
    actions: SetupActions,
    modifier: Modifier = Modifier,
) {
    Box(modifier.fillMaxSize().safeDrawingPadding().testTag(SetupTags.SCREEN), contentAlignment = Alignment.TopCenter) {
        Column(
            Modifier
                .verticalScroll(rememberScrollState())
                .widthIn(max = 520.dp)
                .fillMaxWidth()
                .padding(24.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Text(stringResource(R.string.setup_title), style = MaterialTheme.typography.headlineSmall)
            Text(stringResource(R.string.setup_intro), color = MaterialTheme.colorScheme.onSurfaceVariant)

            Heading(stringResource(R.string.setup_app_language))
            Column(Modifier.selectableGroup()) {
                for (language in listOf(AppLanguage.English, AppLanguage.Portuguese)) {
                    // Each language under its own name, so that it can be found by whoever reads it.
                    Choice(language.autonym.orEmpty(), state.language == language) { actions.onLanguage(language) }
                }
            }

            Heading(stringResource(R.string.setup_appearance))
            Column(Modifier.selectableGroup()) {
                for (appearance in AppAppearance.entries) {
                    Choice(appearance.label(), state.appearance == appearance) { actions.onAppearance(appearance) }
                }
            }

            if (state.canTranslate) {
                Heading(stringResource(R.string.language_translate_title))
                Hint(stringResource(R.string.language_translate_hint))
                Target(state, actions.onTarget)
                if (state.downloadsModel) {
                    Hint(stringResource(R.string.setup_model_hint))
                }
            }

            Heading(stringResource(R.string.language_lookup_title))
            Hint(stringResource(R.string.language_lookup_hint))
            Dictionaries(state, actions.onDictionary)

            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                Button(onClick = actions.onContinue, enabled = !state.saving) { Text(stringResource(R.string.setup_continue)) }
                TextButton(onClick = actions.onSkip, enabled = !state.saving) { Text(stringResource(R.string.setup_skip)) }
            }
        }
    }
}

@Composable
fun AppAppearance.label(): String =
    stringResource(
        when (this) {
            AppAppearance.System -> R.string.theme_system
            AppAppearance.Light -> R.string.theme_light
            AppAppearance.Dark -> R.string.theme_dark
        },
    )

@Composable
private fun Heading(text: String) = Text(text, style = MaterialTheme.typography.titleMedium)

@Composable
private fun Hint(text: String) =
    Text(text, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)

/** A radio button and its label as one row to tap. */
@Composable
internal fun Choice(
    label: String,
    selected: Boolean,
    onSelect: () -> Unit,
) {
    Row(
        Modifier.fillMaxWidth().selectable(selected, role = Role.RadioButton, onClick = onSelect).heightIn(min = 48.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        RadioButton(selected, onClick = null)
        Text(label)
    }
}

@Composable
private fun Target(
    state: SetupState,
    onTarget: (String) -> Unit,
) {
    var open by remember { mutableStateOf(false) }
    Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(stringResource(R.string.setup_translate_into), Modifier.weight(1f))
        Box {
            OutlinedButton(onClick = { open = true }, modifier = Modifier.testTag(SetupTags.TARGET)) {
                Text(if (state.target.isEmpty()) "…" else languageName(state.target))
            }
            DropdownMenu(open, onDismissRequest = { open = false }, modifier = Modifier.heightIn(max = 360.dp)) {
                for (language in state.targets) {
                    DropdownMenuItem(
                        text = { Text(languageName(language)) },
                        onClick = {
                            open = false
                            onTarget(language)
                        },
                    )
                }
            }
        }
    }
}

@Composable
private fun Dictionaries(
    state: SetupState,
    onToggle: (String) -> Unit,
) {
    val context = LocalContext.current
    val note =
        when {
            state.loadingDictionaries -> null
            state.dictionariesFailed -> stringResource(R.string.setup_dictionaries_failed)
            state.dictionaries.isEmpty() -> stringResource(R.string.setup_no_dictionaries)
            else -> stringResource(R.string.setup_dictionaries_hint)
        }
    if (state.loadingDictionaries) LinearProgressIndicator(Modifier.fillMaxWidth())
    note?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant) }
    Column {
        for (dictionary in state.dictionaries) {
            Row(
                Modifier
                    .fillMaxWidth()
                    .testTag(SetupTags.dictionary(dictionary.language))
                    .toggleable(dictionary.checked, role = Role.Checkbox) { onToggle(dictionary.language) }
                    .heightIn(min = 48.dp),
                horizontalArrangement = Arrangement.spacedBy(12.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Checkbox(dictionary.checked, onCheckedChange = null)
                Text(languageName(dictionary.language), Modifier.weight(1f))
                Text(Formatter.formatShortFileSize(context, dictionary.bytes), style = MaterialTheme.typography.bodySmall)
            }
        }
    }
}
