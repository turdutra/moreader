package app.moreader.ui.lang

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.moreader.data.account.AccountSettingsRepository
import app.moreader.data.account.SettingsChange
import app.moreader.data.api.DictionaryInfoDto
import app.moreader.data.api.LANGUAGE_CODE
import app.moreader.data.api.MoreaderApi
import app.moreader.data.lang.InstalledDictionary
import app.moreader.data.lang.LanguageDownloads
import app.moreader.data.lang.LanguagePack
import app.moreader.data.lang.LanguagePrefs
import app.moreader.data.lang.LocalDictionaries
import app.moreader.data.lang.PackDownload
import app.moreader.data.lang.Translator
import app.moreader.data.repo.LoadError
import app.moreader.data.repo.toLoadError
import app.moreader.i18n.AppLanguage
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch

/** One language's dictionary: what the server offers and what is on the device. */
data class DictionaryRow(
    val language: String,
    /** Bytes on the server, or null when the server does not have it (any more). */
    val serverBytes: Long?,
    val installedBytes: Long?,
    val download: PackDownload?,
    /** Wanted on every device of the account (ADR 0025). */
    val onAccount: Boolean = false,
)

data class ModelRow(
    val language: String,
    val downloaded: Boolean,
    val download: PackDownload?,
)

data class LanguagesState(
    val loading: Boolean = true,
    /** The server's list could not be had (offline, or a server without dictionaries). */
    val error: LoadError? = null,
    val dictionaries: List<DictionaryRow> = emptyList(),
    val translationAvailable: Boolean = true,
    /** Downloaded models first, then the rest by name. */
    val models: List<ModelRow> = emptyList(),
    val target: String = "",
    val targets: List<String> = emptyList(),
    /** "Keep the words I look up"; null: the server has no such list. */
    val keepWords: Boolean? = null,
)

class LanguagesViewModel(
    private val api: MoreaderApi,
    private val dictionaries: LocalDictionaries,
    private val downloads: LanguageDownloads,
    private val translator: Translator,
    private val prefs: LanguagePrefs,
    private val onUnauthorized: () -> Unit,
    /** Where choices made here are kept for the account; null without one. */
    private val account: AccountSettingsRepository? = null,
    /** Whether the server keeps looked-up words (ADR 0039). */
    wordsAvailable: Flow<Boolean> = flowOf(false),
) : ViewModel() {
    private data class Server(
        val loading: Boolean = true,
        val list: List<DictionaryInfoDto> = emptyList(),
        val error: LoadError? = null,
    )

    private val server = MutableStateFlow(Server())
    private val models = MutableStateFlow<Set<String>>(emptySet())

    private val wanted =
        account?.settings?.map { it?.dictionaries.orEmpty().toSet() }?.distinctUntilChanged() ?: flowOf(emptySet())

    val state: StateFlow<LanguagesState> =
        combine(
            combine(server, dictionaries.installed, downloads.state, models, prefs.target) { remote, installed, running, have, target ->
                build(remote, installed, running, have, target)
            },
            wanted,
            combine(wordsAvailable, account?.settings ?: flowOf(null)) { has, settings ->
                (settings?.keepWords != false).takeIf { has && account != null }
            },
        ) { state, onAccount, keep ->
            state.copy(dictionaries = state.dictionaries.map { it.copy(onAccount = it.language in onAccount) }, keepWords = keep)
        }.stateIn(viewModelScope, SharingStarted.Eagerly, LanguagesState())

    init {
        refresh()
        // A finished model download shows as downloaded.
        viewModelScope.launch {
            downloads.state
                .map { running -> running.filterKeys { it.kind == LanguagePack.Kind.Model } }
                .distinctUntilChanged()
                .collect { models.value = translator.downloaded() }
        }
    }

    fun setKeepWords(keep: Boolean) {
        viewModelScope.launch { account?.save(SettingsChange(keepWords = keep)) }
    }

    fun refresh() {
        viewModelScope.launch {
            server.value = server.value.copy(loading = true, error = null)
            server.value =
                try {
                    Server(loading = false, list = api.dictionaries().filter { LANGUAGE_CODE.matches(it.lang) })
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    val error = e.toLoadError()
                    if (error == LoadError.SessionExpired) onUnauthorized()
                    Server(loading = false, error = error)
                }
            models.value = translator.downloaded()
        }
    }

    private fun build(
        remote: Server,
        installed: List<InstalledDictionary>,
        running: Map<LanguagePack, PackDownload>,
        have: Set<String>,
        target: String,
    ): LanguagesState {
        val languages = (remote.list.map { it.lang } + installed.map { it.language }).distinct().sorted()
        val rows =
            languages.map { language ->
                DictionaryRow(
                    language = language,
                    serverBytes = remote.list.firstOrNull { it.lang == language }?.size,
                    installedBytes = installed.firstOrNull { it.language == language }?.bytes,
                    download = running[LanguagePack(LanguagePack.Kind.Dictionary, language)],
                )
            }
        val supported = translator.supported()
        val modelRows =
            supported
                .map { ModelRow(it, it in have, running[LanguagePack(LanguagePack.Kind.Model, it)]) }
                .sortedWith(compareByDescending<ModelRow> { it.downloaded }.thenBy { languageName(it.language) })
        // Without translation the choice still matters: the dictionaries have translations too.
        val targets = (supported + remote.list.flatMap { it.targets } + target).distinct().sortedBy { languageName(it) }
        return LanguagesState(
            loading = remote.loading,
            error = remote.error,
            dictionaries = rows,
            translationAvailable = translator.available,
            models = modelRows,
            target = target,
            targets = targets,
        )
    }

    fun downloadDictionary(language: String) {
        downloads.dictionary(api, language, onUnauthorized)
        viewModelScope.launch { account?.wantDictionary(language, true) }
    }

    fun deleteDictionary(language: String) {
        viewModelScope.launch {
            downloads.forget(LanguagePack(LanguagePack.Kind.Dictionary, language))
            dictionaries.delete(language)
            account?.wantDictionary(language, false)
        }
    }

    fun downloadModel(language: String) = downloads.model(language)

    fun deleteModel(language: String) {
        viewModelScope.launch {
            downloads.forget(LanguagePack(LanguagePack.Kind.Model, language))
            translator.delete(language)
            models.value = translator.downloaded()
        }
    }

    fun setTarget(language: String) {
        viewModelScope.launch {
            prefs.setTarget(language)
            account?.save(SettingsChange(translationTarget = language))
        }
    }

    fun setAppLanguage(language: AppLanguage) {
        viewModelScope.launch { account?.save(SettingsChange(uiLanguage = language.tag ?: "system")) }
    }
}
