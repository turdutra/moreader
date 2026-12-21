package app.moreader.ui.phone

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Checkbox
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.data.phone.PhoneBooks

object SignOutTags {
    const val REMOVE_BOOKS = "sign-out-remove-books"
    const val CONFIRM = "sign-out-confirm"
}

/**
 * Signing out keeps the books added from this phone (ADR 0024): when there are some, say so and offer to remove them.
 * With none, it signs out at once.
 */
@Composable
fun SignOutDialog(
    books: PhoneBooks?,
    onSignOut: (removePhoneBooks: Boolean) -> Unit,
    onDismiss: () -> Unit,
) {
    val count by produceState<Int?>(if (books == null) 0 else null, books) {
        if (books != null) value = books.all().size
    }
    var remove by remember { mutableStateOf(false) }
    val known = count ?: return
    if (known == 0) {
        LaunchedEffect(Unit) {
            onDismiss()
            onSignOut(false)
        }
        return
    }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.sign_out_title)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Text(pluralStringResource(R.plurals.sign_out_phone_books, known, known))
                Row(
                    Modifier
                        .fillMaxWidth()
                        .testTag(SignOutTags.REMOVE_BOOKS)
                        .toggleable(remove, role = Role.Checkbox) { remove = it },
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Checkbox(checked = remove, onCheckedChange = null)
                    Text(stringResource(R.string.sign_out_remove_phone_books))
                }
            }
        },
        confirmButton = {
            TextButton(
                onClick = {
                    onDismiss()
                    onSignOut(remove)
                },
                modifier = Modifier.testTag(SignOutTags.CONFIRM),
            ) { Text(stringResource(R.string.menu_sign_out)) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.cancel)) } },
    )
}
