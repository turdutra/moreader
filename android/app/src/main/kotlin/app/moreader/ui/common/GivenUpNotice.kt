package app.moreader.ui.common

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.moreader.R
import app.moreader.data.outbox.GivenUp
import app.moreader.data.outbox.OutboxGroup
import kotlinx.coroutines.launch

object GivenUpTags {
    const val OK = "given-up-ok"
}

/** Tells the user, once, which changes the server never took (ADR 0015, amendment 4). It stays until it is answered. */
@Composable
fun GivenUpNotice(
    givenUp: GivenUp,
    serverId: Long,
) {
    val counts by remember(givenUp, serverId) { givenUp.observe(serverId) }.collectAsStateWithLifecycle(emptyMap())
    val scope = rememberCoroutineScope()
    if (counts.isEmpty()) return
    val seen: () -> Unit = { scope.launch { givenUp.seen(serverId) } }
    AlertDialog(
        onDismissRequest = seen,
        title = { Text(stringResource(R.string.given_up_title)) },
        text = {
            Column {
                Text(stringResource(R.string.given_up_body), Modifier.padding(bottom = 12.dp))
                counts.forEach { (group, count) -> Text(stringResource(R.string.given_up_line, stringResource(group.label), count)) }
            }
        },
        confirmButton = {
            TextButton(onClick = seen, modifier = Modifier.testTag(GivenUpTags.OK)) { Text(stringResource(R.string.ok)) }
        },
    )
}

/** What the user is told a kind of change is. */
internal val OutboxGroup.label: Int
    get() =
        when (this) {
            OutboxGroup.Listening -> R.string.given_up_listening

            OutboxGroup.Reviews -> R.string.given_up_reviews

            OutboxGroup.Folders -> R.string.tab_folders

            OutboxGroup.Hidden -> R.string.given_up_hidden

            OutboxGroup.Marks -> R.string.given_up_marks

            OutboxGroup.Clippings -> R.string.clippings_title

            OutboxGroup.Positions -> R.string.given_up_positions

            // Unknown kinds are never given up.
            OutboxGroup.Settings, OutboxGroup.Other -> R.string.given_up_settings
        }
