package app.moreader.ui.setup

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import app.moreader.R
import app.moreader.ui.theme.AppAppearance

/** System, light or dark, from the account menu; a tap applies at once. */
@Composable
fun AppearanceDialog(
    current: AppAppearance,
    onChoose: (AppAppearance) -> Unit,
    onDismiss: () -> Unit,
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.appearance_title)) },
        text = {
            Column(Modifier.selectableGroup()) {
                for (appearance in AppAppearance.entries) {
                    Choice(appearance.label(), current == appearance) { onChoose(appearance) }
                }
            }
        },
        confirmButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.appearance_close)) } },
    )
}
