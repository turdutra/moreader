package app.moreader.ui.downloads

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import app.moreader.AccountServices
import app.moreader.R
import app.moreader.data.download.AfterFinish
import app.moreader.data.download.DownloadSettings
import app.moreader.data.download.DownloadSettingsStore
import app.moreader.ui.common.formatBytes

object DownloadSettingsTags {
    const val SCREEN = "download-settings"
    const val BACK = "download-settings-back"
}

class DownloadSettingsActions(
    val onWifiOnly: (Boolean) -> Unit,
    val onLimitGb: (Int) -> Unit,
    val onComicWidth: (Int) -> Unit,
    val onAfterFinish: (AfterFinish) -> Unit,
    /** Books from the phone (ADR 0024). */
    val onCheckPhoneBooks: (Boolean) -> Unit,
)

/** The download settings over whatever is on screen: opened by the gear of the Downloads tab and the account menu. */
@Composable
fun DownloadSettingsDialog(
    account: AccountServices,
    store: DownloadSettingsStore,
    onDismiss: () -> Unit,
) {
    val viewModel: DownloadsViewModel =
        viewModel(
            key = "download-settings-${account.session.serverId}-${account.session.user.id}-${account.session.signedInAt}",
            factory = viewModelFactory { initializer { DownloadsViewModel(account.downloads, store) } },
        )
    val state by viewModel.state.collectAsStateWithLifecycle()
    Dialog(onDismissRequest = onDismiss, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        DownloadSettingsScreen(
            settings = state.settings,
            actions =
                DownloadSettingsActions(
                    onWifiOnly = viewModel::setWifiOnly,
                    onLimitGb = viewModel::setLimitGb,
                    onComicWidth = viewModel::setComicWidth,
                    onAfterFinish = viewModel::setAfterFinish,
                    onCheckPhoneBooks = viewModel::setCheckPhoneBooks,
                ),
            onBack = onDismiss,
            modifier = Modifier.fillMaxSize(),
            background = { BackgroundDownloadsSection() },
        )
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun DownloadSettingsScreen(
    settings: DownloadSettings,
    actions: DownloadSettingsActions,
    onBack: () -> Unit,
    modifier: Modifier = Modifier,
    /** The "Background downloads" section (it reads system state, so the caller gives it). */
    background: @Composable () -> Unit = {},
) {
    Scaffold(
        modifier = modifier.testTag(DownloadSettingsTags.SCREEN),
        containerColor = MaterialTheme.colorScheme.background,
        topBar = {
            TopAppBar(
                title = { Text(stringResource(R.string.downloads_settings)) },
                navigationIcon = {
                    IconButton(onClick = onBack, modifier = Modifier.testTag(DownloadSettingsTags.BACK)) {
                        Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = stringResource(R.string.back))
                    }
                },
            )
        },
    ) { padding ->
        Column(Modifier.padding(padding).verticalScroll(rememberScrollState())) {
            SettingsCard(settings, actions)
            background()
        }
    }
}

@Composable
private fun SettingsCard(
    settings: DownloadSettings,
    actions: DownloadSettingsActions,
) {
    Card(
        Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp),
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainer),
    ) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text(stringResource(R.string.downloads_wifi_only), style = MaterialTheme.typography.bodyLarge)
                    Text(stringResource(R.string.downloads_wifi_only_hint), style = MaterialTheme.typography.bodySmall)
                }
                Switch(checked = settings.wifiOnly, onCheckedChange = actions.onWifiOnly, modifier = Modifier.testTag(DownloadsTags.WIFI))
            }
            HorizontalDivider()
            Choice(
                label = stringResource(R.string.downloads_limit),
                current =
                    if (settings.limitBytes <= 0) {
                        stringResource(R.string.downloads_no_limit)
                    } else {
                        formatBytes(settings.limitBytes)
                    },
                options =
                    DownloadSettings.LIMITS_GB.map {
                        (if (it == 0) stringResource(R.string.downloads_no_limit) else "$it GB") to it
                    },
                onPick = actions.onLimitGb,
            )
            Choice(
                label = stringResource(R.string.downloads_comic_width),
                current =
                    if (settings.comicWidth == 0) {
                        stringResource(R.string.downloads_comic_original)
                    } else {
                        stringResource(R.string.downloads_comic_px, settings.comicWidth)
                    },
                options =
                    DownloadSettings.COMIC_WIDTHS.map {
                        (
                            if (it ==
                                0
                            ) {
                                stringResource(R.string.downloads_comic_original)
                            } else {
                                stringResource(R.string.downloads_comic_px, it)
                            }
                        ) to
                            it
                    },
                onPick = actions.onComicWidth,
            )
            Text(stringResource(R.string.downloads_comic_hint), style = MaterialTheme.typography.bodySmall)
            HorizontalDivider()
            val after =
                listOf(
                    stringResource(R.string.downloads_after_finish_ask),
                    stringResource(R.string.downloads_after_finish_remove),
                    stringResource(R.string.downloads_after_finish_keep),
                )
            Choice(
                label = stringResource(R.string.downloads_after_finish),
                current = after[settings.afterFinish.ordinal],
                options = after.mapIndexed { index, text -> text to index },
                onPick = { actions.onAfterFinish(AfterFinish.entries[it]) },
                modifier = Modifier.testTag(DownloadsTags.AFTER_FINISH),
            )
            HorizontalDivider()
            Row(verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text(stringResource(R.string.phone_check_setting), style = MaterialTheme.typography.bodyLarge)
                    Text(stringResource(R.string.phone_check_setting_hint), style = MaterialTheme.typography.bodySmall)
                }
                Switch(
                    checked = settings.checkPhoneBooks,
                    onCheckedChange = actions.onCheckPhoneBooks,
                    modifier = Modifier.testTag(DownloadsTags.CHECK_PHONE),
                )
            }
        }
    }
}

@Composable
private fun Choice(
    label: String,
    current: String,
    options: List<Pair<String, Int>>,
    onPick: (Int) -> Unit,
    modifier: Modifier = Modifier,
) {
    var open by remember { mutableStateOf(false) }
    Row(verticalAlignment = Alignment.CenterVertically) {
        Text(label, Modifier.weight(1f), style = MaterialTheme.typography.bodyLarge)
        Box {
            OutlinedButton(onClick = { open = true }, modifier = modifier) { Text(current) }
            DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
                options.forEach { (text, value) ->
                    DropdownMenuItem(
                        text = { Text(text) },
                        onClick = {
                            open = false
                            onPick(value)
                        },
                    )
                }
            }
        }
    }
}
