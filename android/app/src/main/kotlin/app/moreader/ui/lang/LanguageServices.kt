package app.moreader.ui.lang

import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import app.moreader.data.account.AccountSettingsRepository
import app.moreader.data.api.MoreaderApi
import app.moreader.data.lang.LanguageDownloads
import app.moreader.data.lang.LanguagePack
import app.moreader.data.lang.LanguagePrefs
import app.moreader.data.lang.LocalDictionaries
import app.moreader.data.lang.LookupController
import app.moreader.data.lang.LookupKind
import app.moreader.data.lang.LookupState
import app.moreader.data.lang.PackDownload
import app.moreader.data.lang.Translator
import app.moreader.data.lang.primaryLanguage
import app.moreader.data.repo.LoadError
import app.moreader.data.repo.toLoadError
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch

/** What the Languages screen and the popup over a selection are made of (ADR 0007). */
class LanguageServices(
    val dictionaries: LocalDictionaries,
    val downloads: LanguageDownloads,
    val translator: Translator,
    val prefs: LanguagePrefs,
)

/** The popup's state for one reader. */
class LookupViewModel(
    private val services: LanguageServices,
    private val api: MoreaderApi,
    private val onUnauthorized: () -> Unit,
    /** Where the dictionaries wanted on every device are kept (ADR 0025); null without an account. */
    private val account: AccountSettingsRepository? = null,
) : ViewModel() {
    val controller =
        LookupController(
            viewModelScope,
            services.dictionaries,
            services.translator,
            target = { services.prefs.target() },
            finished = services.downloads.finished,
            serverDictionaries = ::serverDictionaries,
        )

    val downloads: StateFlow<Map<LanguagePack, PackDownload>> = services.downloads.state

    /** The book is closed: a loaded translation model is tens of megabytes. */
    override fun onCleared() = services.translator.release()

    /** Known before the first selection, so that the popup opens with its buttons; reads this device only. */
    private val target: StateFlow<String?> = services.prefs.target.stateIn(viewModelScope, SharingStarted.Eagerly, null)

    /** Whether "Translate" can work for a book in [language]. */
    @Composable
    fun canTranslate(language: String?): Boolean {
        val into by target.collectAsStateWithLifecycle()
        return into?.let { services.translator.canTranslate(primaryLanguage(language), primaryLanguage(it) ?: "en") } == true
    }

    fun download(pack: LanguagePack) {
        when (pack.kind) {
            LanguagePack.Kind.Dictionary -> {
                services.downloads.dictionary(api, pack.language, onUnauthorized)
                viewModelScope.launch { account?.wantDictionary(pack.language, true) }
            }

            LanguagePack.Kind.Model -> {
                services.downloads.model(pack.language)
            }
        }
    }

    private suspend fun serverDictionaries(): Set<String>? =
        try {
            api.dictionaries().map { it.lang }.toSet()
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            if (e.toLoadError() == LoadError.SessionExpired) onUnauthorized()
            null
        }
}

/** The dictionary entry or the translation of the selection, whichever button was pressed. */
@Composable
fun LookupPanel(
    viewModel: LookupViewModel,
    kind: LookupKind,
    text: String,
    language: String?,
) {
    val state by viewModel.controller.state.collectAsStateWithLifecycle()
    val downloads by viewModel.downloads.collectAsStateWithLifecycle()
    LaunchedEffect(kind, text, language) { viewModel.controller.show(kind, text, language) }
    // The next panel asks again: a dictionary or a model may have been downloaded meanwhile.
    DisposableEffect(viewModel) { onDispose { viewModel.controller.forget() } }
    // Until the controller has heard of this question, what it holds is about an earlier one.
    val about = state.kind == kind && state.text == text.trim() && state.source == primaryLanguage(language)
    LookupContent(if (about) state else LookupState(kind), downloads, viewModel::download)
}
