package app.moreader.ui.setup

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.moreader.data.account.AccountSettingsRepository
import app.moreader.data.account.SettingsChange
import app.moreader.data.account.SetupOriginals
import app.moreader.data.api.DictionaryInfoDto
import app.moreader.data.api.LANGUAGE_CODE
import app.moreader.data.api.MoreaderApi
import app.moreader.data.lang.LanguageDownloads
import app.moreader.data.lang.LanguagePrefs
import app.moreader.data.lang.LocalDictionaries
import app.moreader.data.lang.Translator
import app.moreader.data.repo.LoadError
import app.moreader.data.repo.toLoadError
import app.moreader.i18n.AppLanguage
import app.moreader.ui.lang.languageName
import app.moreader.ui.theme.AppAppearance
import app.moreader.ui.theme.AppearanceStore
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.async
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** A dictionary the server offers. */
data class SetupDictionary(
    val language: String,
    val bytes: Long,
    val checked: Boolean,
)

data class SetupState(
    /** Never [AppLanguage.System]: the screen shows the language in use. */
    val language: AppLanguage,
    val appearance: AppAppearance,
    val target: String = "",
    val targets: List<String> = emptyList(),
    val loadingDictionaries: Boolean = true,
    val dictionariesFailed: Boolean = false,
    val dictionaries: List<SetupDictionary> = emptyList(),
    val saving: Boolean = false,
    /** The languages whose translation model has to be fetched (none without a translator; English is built in). */
    val modelLanguages: Set<String> = emptySet(),
    /** False on a phone without Play services: "Translate sentences" is not offered. */
    val canTranslate: Boolean = true,
) {
    /** "Continue" also downloads the translation model of [target]. */
    val downloadsModel get() = target in modelLanguages
}

/**
 * The first-login setup (ADR 0025). The language and the appearance apply while they are picked; "Continue" saves the
 * choices for the account and starts the dictionary downloads, "Skip" puts the two back and only marks the setup done.
 */
class SetupViewModel(
    private val api: MoreaderApi,
    private val settings: AccountSettingsRepository,
    private val dictionaries: LocalDictionaries,
    private val downloads: LanguageDownloads,
    private val translator: Translator,
    private val prefs: LanguagePrefs,
    private val appearanceStore: AppearanceStore,
    /** The app's language choice when the screen opens, and the language that shows then. */
    originalLanguage: AppLanguage,
    shownLanguage: AppLanguage,
    private val onUnauthorized: () -> Unit,
) : ViewModel() {
    private val _state =
        MutableStateFlow(
            SetupState(
                shownLanguage,
                appearanceStore.state.value,
                modelLanguages = translator.supported().toSet() - "en",
                canTranslate = translator.available,
            ),
        )
    val state: StateFlow<SetupState> = _state.asStateFlow()

    /** Read before anything is previewed; what an earlier, unfinished visit kept wins. */
    private val originals =
        SetupOriginals(originalLanguage.tag ?: "system", appearanceStore.state.value.wire).let { now ->
            viewModelScope.async { settings.keepOriginals(now) }
        }

    init {
        viewModelScope.launch {
            val target = prefs.target()
            _state.update { it.copy(target = target, targets = targets(emptyList(), target)) }
            val wanted = settings
                .current()
                ?.dictionaries
                .orEmpty()
                .toSet()
            try {
                val list = api.dictionaries().filter { LANGUAGE_CODE.matches(it.lang) }.sortedBy { languageName(it.lang) }
                _state.update { current ->
                    current.copy(
                        loadingDictionaries = false,
                        dictionaries = list.map { SetupDictionary(it.lang, it.size, it.lang in wanted) },
                        targets = targets(list, current.target),
                    )
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                if (e.toLoadError() == LoadError.SessionExpired) onUnauthorized()
                _state.update { it.copy(loadingDictionaries = false, dictionariesFailed = true) }
            }
        }
    }

    private fun targets(
        list: List<DictionaryInfoDto>,
        target: String,
    ) = (translator.supported() + list.flatMap { it.targets } + target).distinct().sortedBy { languageName(it) }

    fun pickLanguage(language: AppLanguage) = _state.update { it.copy(language = language) }

    fun pickAppearance(appearance: AppAppearance) {
        appearanceStore.set(appearance)
        _state.update { it.copy(appearance = appearance) }
    }

    fun pickTarget(language: String) = _state.update { it.copy(target = language) }

    fun toggleDictionary(language: String) =
        _state.update { current ->
            current.copy(dictionaries = current.dictionaries.map { if (it.language == language) it.copy(checked = !it.checked) else it })
        }

    fun finish() {
        val chosen = _state.value
        if (chosen.saving) return
        _state.update { it.copy(saving = true) }
        viewModelScope.launch {
            val checked = chosen.dictionaries.filter { it.checked }.map { it.language }
            val installed =
                dictionaries.installed.value
                    .map { it.language }
                    .toSet()
            for (language in checked - installed) downloads.dictionary(api, language, onUnauthorized)
            if (chosen.canTranslate && chosen.downloadsModel) downloads.model(chosen.target)
            // Without a translator nobody was asked: dictionaries then show words in the language of the app.
            val target = if (chosen.canTranslate) chosen.target else chosen.language.tag?.substringBefore('-') ?: chosen.target
            settings.save(
                SettingsChange(
                    uiLanguage = chosen.language.tag,
                    appearance = chosen.appearance.wire,
                    translationTarget = target.takeIf { LANGUAGE_CODE.matches(it) },
                    // The server did not say what it has: the saved list stays.
                    dictionaries = checked.takeUnless { chosen.dictionariesFailed || chosen.loadingDictionaries },
                    setupDone = true,
                ),
            )
            settings.forgetOriginals()
        }
    }

    /** [restoreLanguage] puts the app's language back to what it was before this screen. */
    fun skip(restoreLanguage: (AppLanguage) -> Unit) {
        if (_state.value.saving) return
        _state.update { it.copy(saving = true) }
        viewModelScope.launch {
            val before = originals.await()
            restoreLanguage(AppLanguage.of(before.language))
            appearanceStore.set(AppAppearance.of(before.appearance))
            settings.save(SettingsChange(setupDone = true))
            settings.forgetOriginals()
        }
    }
}
