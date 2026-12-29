package app.moreader.ui.menu

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.data.download.DownloadState
import app.moreader.ui.common.formatBytes
import app.moreader.ui.downloads.DownloadsState

object MenuTags {
    const val SCREEN = "menu-screen"
    const val DOT = "menu-dot"
    const val DOWNLOADS = "menu-downloads"
    const val TRASH = "menu-trash"
}

/** What each row of the Menu does; a row without its action is left out. */
class MenuActions(
    val onDownloads: (() -> Unit)?,
    val onLibrarySettings: (() -> Unit)?,
    val onLanguages: (() -> Unit)?,
    val onLibraries: (() -> Unit)?,
    val onAppearance: (() -> Unit)?,
    val onCheckUpdates: (() -> Unit)?,
    /** Only when there are reports. */
    val onCrashReports: (() -> Unit)? = null,
    val onSignOut: () -> Unit,
    /** The trash (ADR 0030), for admins. */
    val onTrash: (() -> Unit)? = null,
)

/** The Menu tab (ADR 0023): who is signed in where, then one plain list. */
@Composable
fun MenuScreen(
    username: String,
    host: String,
    downloads: DownloadsState?,
    /** The version that can be installed, or null. */
    newVersion: String?,
    actions: MenuActions,
) {
    Scaffold(containerColor = MaterialTheme.colorScheme.background) { padding ->
        Column(
            Modifier
                .padding(padding)
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .testTag(MenuTags.SCREEN),
        ) {
            Column(Modifier.padding(horizontal = 16.dp, vertical = 16.dp)) {
                Text(username, style = MaterialTheme.typography.titleMedium)
                Text(host, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
            HorizontalDivider()
            actions.onDownloads?.let {
                Row(R.string.downloads_and_storage, it, downloads?.let { state -> downloadsLine(state) }, MenuTags.DOWNLOADS)
            }
            actions.onLibrarySettings?.let { Row(R.string.library_settings, it) }
            actions.onLanguages?.let { Row(R.string.menu_languages, it) }
            actions.onLibraries?.let { Row(R.string.menu_libraries, it) }
            actions.onAppearance?.let { Row(R.string.menu_appearance, it) }
            actions.onTrash?.let { Row(R.string.trash_title, it, tag = MenuTags.TRASH) }
            actions.onCheckUpdates?.let {
                Row(
                    R.string.menu_check_updates,
                    it,
                    newVersion?.let { v ->
                        stringResource(R.string.menu_update_available, v)
                    },
                )
            }
            actions.onCrashReports?.let { Row(R.string.crash_reports, it) }
            Row(R.string.menu_sign_out, actions.onSignOut)
        }
    }
}

/** What failed before what is on its way, else what the books take. */
@Composable
private fun downloadsLine(state: DownloadsState): String {
    val failed = state.items.count { it.state == DownloadState.FAILED }
    val running = state.items.count { it.state == DownloadState.RUNNING }
    val waiting = state.unfinished.size - failed - running
    return when {
        failed > 0 -> pluralStringResource(R.plurals.downloads_status_failed, failed, failed)
        running > 0 -> stringResource(R.string.downloads_status_running, running)
        waiting > 0 -> stringResource(R.string.downloads_status_waiting, waiting)
        else -> stringResource(R.string.downloads_status_used, formatBytes(state.usedBytes))
    }
}

@Composable
private fun Row(
    label: Int,
    onClick: () -> Unit,
    line: String? = null,
    tag: String = "menu-$label",
) {
    ListItem(
        headlineContent = { Text(stringResource(label)) },
        supportingContent = line?.let { { Text(it) } },
        colors = ListItemDefaults.colors(containerColor = MaterialTheme.colorScheme.background),
        modifier = Modifier.clickable(onClick = onClick).testTag(tag),
    )
}
