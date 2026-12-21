package app.moreader.ui.lang

import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import app.moreader.data.lang.LanguageDownloads
import app.moreader.data.lang.LanguagePrefs
import app.moreader.data.lang.LocalDictionaries
import app.moreader.data.lang.LookupController
import app.moreader.data.lang.Translator

/** What the Languages screen and the popup over a selection are made of (ADR 0007). */
class LanguageServices(
    val dictionaries: LocalDictionaries,
    val downloads: LanguageDownloads,
    val translator: Translator,
    val prefs: LanguagePrefs,
)

/** The popup's state for one reader. */
class LookupViewModel(
    services: LanguageServices,
) : ViewModel() {
    val controller =
        LookupController(viewModelScope, services.dictionaries, services.translator, target = { services.prefs.target() })
}

/** The dictionary and translation of the selection, following it while it changes. */
@Composable
fun LookupPanel(
    viewModel: LookupViewModel,
    text: String,
    language: String?,
) {
    val state by viewModel.controller.state.collectAsStateWithLifecycle()
    LaunchedEffect(text, language) { viewModel.controller.show(text, language) }
    // The next popup asks again: a dictionary or a model may have been downloaded meanwhile.
    DisposableEffect(viewModel) { onDispose { viewModel.controller.forget() } }
    LookupContent(state)
}
