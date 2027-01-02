package app.moreader.ui.reader

import android.content.Context
import android.net.Uri
import android.provider.OpenableColumns
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.moreader.AccountServices
import app.moreader.R
import app.moreader.data.fonts.FontProblem
import app.moreader.data.words.WordRepository
import app.moreader.data.words.sentenceAround
import app.moreader.feature.reader.OwnFonts
import app.moreader.feature.reader.ReaderTags
import app.moreader.feature.reader.marks.ReaderSelection
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull

/** "Look up" on [selection]: the word is kept with its sentence and its place (ADR 0039). */
suspend fun WordRepository.looked(
    selection: ReaderSelection,
    language: String?,
    itemId: Long,
) {
    val text = selection.locator["text"] as? JsonObject

    fun part(name: String) = (text?.get(name) as? JsonPrimitive)?.contentOrNull.orEmpty()
    val sentence = sentenceAround(part("before"), selection.text, part("after"), language)
    looked(selection.text, language, sentence, itemId, selection.locator)
}

private fun fileName(
    context: Context,
    uri: Uri,
): String =
    runCatching {
        context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { rows ->
            if (rows.moveToFirst()) rows.getString(0) else null
        }
    }.getOrNull() ?: uri.lastPathSegment.orEmpty()

private fun FontProblem.message(): Int =
    when (this) {
        FontProblem.NotAFont -> R.string.font_not_a_font
        FontProblem.TooLarge -> R.string.font_too_large
        FontProblem.TooMany -> R.string.font_too_many
        FontProblem.Offline -> R.string.font_offline
        FontProblem.Refused -> R.string.font_refused
    }

/** The account's own fonts for the reading settings; null where there is no account. Adding needs a server that takes them. */
@Composable
fun rememberOwnFonts(
    account: AccountServices?,
    scope: CoroutineScope,
): OwnFonts? {
    if (account == null) return null
    val repository = account.fonts
    val fonts by repository.fonts.collectAsStateWithLifecycle()
    val available by remember(repository) { repository.available }.collectAsStateWithLifecycle(false)
    var problem by remember(repository) { mutableStateOf<FontProblem?>(null) }
    val context = LocalContext.current.applicationContext
    val said = problem?.let { stringResource(it.message()) }
    // What another device added comes with the sync that follows the opening of every book.
    LaunchedEffect(repository) { repository.load() }
    return OwnFonts(
        fonts = fonts.orEmpty(),
        known = fonts != null,
        onAdd =
            if (!available) {
                null
            } else {
                { uri ->
                    problem = null
                    scope.launch {
                        problem = repository.add(fileName(context, uri)) { context.contentResolver.openInputStream(uri) }
                    }
                }
            },
        onDelete =
            if (!available) {
                null
            } else {
                { font ->
                    problem = null
                    scope.launch { problem = repository.delete(font.id) }
                }
            },
        problem = said,
    )
}

/** "Just look" over the comic reader. */
@Composable
fun ComicLookingLine(onKeep: () -> Unit) {
    Box(Modifier.fillMaxSize()) {
        Surface(
            Modifier.align(Alignment.TopCenter).windowInsetsPadding(WindowInsets.statusBars).testTag(ReaderTags.LOOKING),
            color = MaterialTheme.colorScheme.surface.copy(alpha = 0.92f),
            shape = MaterialTheme.shapes.small,
        ) {
            Row(Modifier.padding(start = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(stringResource(R.string.just_looking), style = MaterialTheme.typography.bodySmall)
                TextButton(onClick = onKeep, modifier = Modifier.testTag(ReaderTags.KEEP_PLACE)) {
                    Text(stringResource(R.string.keep_place), style = MaterialTheme.typography.labelMedium)
                }
            }
        }
    }
}
