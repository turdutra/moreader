package app.moreader.ui.common

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.moreader.R
import app.moreader.data.sync.LostChanges
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle

object RestoredTags {
    const val SEND = "restored-send"
    const val LEAVE = "restored-leave"
}

/**
 * Asks once what becomes of the changes that only this phone has since the server was restored from an older copy (ADR
 * 0038). Waved away it answers nothing, and comes again with the next start of the app.
 */
@Composable
fun RestoredNotice(lost: LostChanges) {
    val asked by remember(lost) { lost.observe() }.collectAsStateWithLifecycle(null)
    var later by remember(lost) { mutableStateOf<Long?>(null) }
    val scope = rememberCoroutineScope()
    val question = asked?.takeIf { it.id != later } ?: return
    val locale = LocalConfiguration.current.locales[0]
    val until =
        remember(question.until, locale) {
            DateTimeFormatter
                .ofLocalizedDateTime(FormatStyle.MEDIUM, FormatStyle.SHORT)
                .withLocale(locale)
                .format(Instant.ofEpochSecond(question.until).atZone(ZoneId.systemDefault()))
        }

    fun answer(send: Boolean) {
        scope.launch { withContext(NonCancellable) { lost.answer(question.id, send) } }
    }
    AlertDialog(
        onDismissRequest = { later = question.id },
        title = { Text(stringResource(R.string.restored_title)) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState())) {
                Text(stringResource(R.string.restored_body, until), Modifier.padding(bottom = 12.dp))
                question.counts.forEach { (group, count) ->
                    Text(stringResource(R.string.given_up_line, stringResource(group.label), count))
                }
                if (question.waitForBooks > 0) {
                    Text(
                        pluralStringResource(R.plurals.restored_waiting, question.waitForBooks, question.waitForBooks),
                        Modifier.padding(top = 12.dp),
                    )
                }
                Text(stringResource(R.string.restored_question), Modifier.padding(top = 12.dp))
            }
        },
        confirmButton = {
            TextButton(onClick = { answer(true) }, modifier = Modifier.testTag(RestoredTags.SEND)) {
                Text(stringResource(R.string.restored_send))
            }
        },
        dismissButton = {
            TextButton(onClick = { answer(false) }, modifier = Modifier.testTag(RestoredTags.LEAVE)) {
                Text(stringResource(R.string.restored_leave))
            }
        },
    )
}
