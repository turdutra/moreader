package app.moreader.ui.downloads

import android.Manifest
import android.app.ActivityManager
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.LifecycleResumeEffect
import app.moreader.R
import app.moreader.work.isBatteryExempt

object BackgroundTags {
    const val ALLOW = "background-allow-notifications"
    const val NOT_NOW = "background-not-now"
    const val NOTIFICATIONS = "background-notification-settings"
    const val BATTERY = "background-battery-settings"
    const val APP = "background-app-settings"
}

/** What the system says about downloads running while the app is not on screen. */
data class BackgroundState(
    val batteryExempt: Boolean,
    val notificationsOn: Boolean,
    /** The user (or the maker's software) restricted the app in the background: downloads wait. */
    val restricted: Boolean = false,
)

/**
 * Before the first download on Android 13+ without the notification permission: says what it is for and asks. The
 * download starts whatever the answer is. [start] runs the download; [NotificationPromptDialog] shows the question.
 */
@Stable
class NotificationPrompt internal constructor(
    private val shouldAsk: () -> Boolean,
    private val markAsked: () -> Unit,
    private val request: () -> Unit,
) {
    private var pending by mutableStateOf<(() -> Unit)?>(null)
    val asking: Boolean get() = pending != null

    fun start(download: () -> Unit) {
        if (shouldAsk()) pending = download else download()
    }

    fun answer(allow: Boolean) {
        val download = pending ?: return
        pending = null
        markAsked()
        if (allow) request()
        download()
    }
}

@Composable
fun rememberNotificationPrompt(): NotificationPrompt {
    val context = LocalContext.current
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) {}
    return remember(context, launcher) {
        val prefs = context.getSharedPreferences("download_prompts", Context.MODE_PRIVATE)
        NotificationPrompt(
            shouldAsk = {
                Build.VERSION.SDK_INT >= 33 &&
                    !prefs.getBoolean(ASKED, false) &&
                    ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) !=
                    PackageManager.PERMISSION_GRANTED
            },
            markAsked = { prefs.edit().putBoolean(ASKED, true).apply() },
            request = { if (Build.VERSION.SDK_INT >= 33) launcher.launch(Manifest.permission.POST_NOTIFICATIONS) },
        )
    }
}

private const val ASKED = "notifications_explained"

@Composable
fun NotificationPromptDialog(prompt: NotificationPrompt) {
    if (!prompt.asking) return
    AlertDialog(
        // Dismissing the explanation does not cancel the download the user tapped.
        onDismissRequest = { prompt.answer(allow = false) },
        title = { Text(stringResource(R.string.download_notifications_title)) },
        text = { Text(stringResource(R.string.download_notifications_body)) },
        confirmButton = {
            TextButton(onClick = { prompt.answer(allow = true) }, modifier = Modifier.testTag(BackgroundTags.ALLOW)) {
                Text(stringResource(R.string.download_notifications_allow))
            }
        },
        dismissButton = {
            TextButton(onClick = { prompt.answer(allow = false) }, modifier = Modifier.testTag(BackgroundTags.NOT_NOW)) {
                Text(stringResource(R.string.download_notifications_not_now))
            }
        },
    )
}

/** The "Background downloads" section of the "Downloads and storage" page, with the system's current answers. */
@Composable
fun BackgroundDownloadsSection() {
    val context = LocalContext.current

    fun read() =
        BackgroundState(
            isBatteryExempt(context),
            NotificationManagerCompat.from(context).areNotificationsEnabled(),
            isBackgroundRestricted(context),
        )
    var state by remember { mutableStateOf(read()) }
    // Back from the system settings, the answers may be different.
    LifecycleResumeEffect(context) {
        state = read()
        onPauseOrDispose {}
    }
    BackgroundDownloadsCard(
        state = state,
        onBatterySettings = { context.openSettings(Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS)) },
        onAppSettings = {
            context.openSettings(
                Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", context.packageName, null)),
            )
        },
        onNotificationSettings = {
            context.openSettings(
                Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName),
            )
        },
    )
}

fun isBackgroundRestricted(context: Context): Boolean =
    Build.VERSION.SDK_INT >= Build.VERSION_CODES.P &&
        context.getSystemService(ActivityManager::class.java)?.isBackgroundRestricted == true

private fun Context.openSettings(intent: Intent) {
    try {
        startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    } catch (_: ActivityNotFoundException) {
        // A system without this screen: nothing to open.
    }
}

@Composable
fun BackgroundDownloadsCard(
    state: BackgroundState,
    onBatterySettings: () -> Unit,
    onNotificationSettings: () -> Unit,
    onAppSettings: () -> Unit = {},
) {
    Card(
        Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp),
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainer),
    ) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(stringResource(R.string.background_title), style = MaterialTheme.typography.titleSmall)
            if (state.restricted) {
                Text(stringResource(R.string.background_restricted), style = MaterialTheme.typography.bodyMedium)
                OutlinedButton(onClick = onAppSettings, modifier = Modifier.testTag(BackgroundTags.APP)) {
                    Text(stringResource(R.string.background_app_settings))
                }
            }
            Text(
                stringResource(if (state.batteryExempt) R.string.background_exempt else R.string.background_optimised),
                style = MaterialTheme.typography.bodyMedium,
            )
            OutlinedButton(onClick = onBatterySettings, modifier = Modifier.testTag(BackgroundTags.BATTERY)) {
                Text(stringResource(R.string.background_battery_settings))
            }
            if (!state.notificationsOn) {
                Text(stringResource(R.string.background_notifications_off), style = MaterialTheme.typography.bodyMedium)
                OutlinedButton(onClick = onNotificationSettings, modifier = Modifier.testTag(BackgroundTags.NOTIFICATIONS)) {
                    Text(stringResource(R.string.background_notification_settings))
                }
            }
            Text(stringResource(R.string.background_manufacturers), style = MaterialTheme.typography.bodySmall)
        }
    }
}
