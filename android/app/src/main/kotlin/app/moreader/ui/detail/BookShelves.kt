package app.moreader.ui.detail

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material3.AssistChip
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.InputChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.data.library.ShelfLibrary
import app.moreader.data.library.asciiLower
import app.moreader.data.model.WorkDetail
import app.moreader.ui.common.GENRE_SLUGS
import app.moreader.ui.common.LibraryTap
import app.moreader.ui.common.genreName
import app.moreader.ui.common.message
import app.moreader.ui.shelves.ShelfPickerSheet
import java.text.Collator

object BookGroupTags {
    const val SHELF_ADD = "book-shelf-add"
    const val ABOUT = "book-about"
    const val ABOUT_MORE = "book-about-more"
    const val EDIT = "book-about-edit"
    const val SHEET = "book-about-sheet"
    const val TAG_NAME = "book-about-tag-name"
    const val TAG_ADD = "book-about-tag-add"
    const val SAVE = "book-about-save"
    const val AS_FOUND = "book-about-as-found"
    const val CANCEL = "book-about-cancel"

    fun shelf(id: Long) = "book-shelf-$id"

    fun genre(slug: String) = "book-genre-$slug"

    fun tag(tag: String) = "book-tag-$tag"

    fun editGenre(slug: String) = "book-edit-genre-$slug"

    fun removeTag(tag: String) = "book-remove-tag-$tag"
}

/** How many genres and tags show before "+5". */
private const val FIRST_ABOUT = 3

private const val MAX_GENRES = 5
private const val MAX_TAGS = 15
private const val MAX_TAG_LENGTH = 60

/** The shelves this book is on (ADR 0036), and "+ Add". */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun BookShelves(
    personal: WorkPersonal,
    actions: WorkPersonalActions,
    onTap: ((LibraryTap) -> Unit)?,
) {
    var adding by rememberSaveable { mutableStateOf(false) }
    val shelves = remember(personal.folders) { ShelfLibrary.shelvesOf(personal.folders) }
    Column {
        Text(stringResource(R.string.shelves), style = MaterialTheme.typography.titleSmall)
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            shelves.filter { it.id in personal.inFolders }.forEach { shelf ->
                FilterChip(
                    selected = true,
                    onClick = { onTap?.invoke(LibraryTap.Shelf(shelf.id)) },
                    label = { Text(shelf.name) },
                    modifier = Modifier.testTag(BookGroupTags.shelf(shelf.id)),
                )
            }
            AssistChip(
                onClick = { adding = true },
                label = { Text(stringResource(R.string.shelf_add)) },
                modifier = Modifier.testTag(BookGroupTags.SHELF_ADD),
            )
        }
    }
    if (adding) {
        ShelfPickerSheet(
            stringResource(R.string.shelves),
            shelves,
            ticked = personal.inFolders,
            onPick = { shelf, add -> actions.onToggleFolder(shelf.id, add) },
            onNew = actions.onNewShelf,
            onDismiss = { adding = false },
        )
    }
}

/** A genre or a tag of a book. */
private data class About(
    val name: String,
    val tap: LibraryTap,
    val tag: String,
)

/** What the book is about: the first genres and tags, the others after "+5"; a pencil for who may correct them. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun BookAbout(
    work: WorkDetail,
    saving: AboutSave,
    offline: Boolean,
    onTap: ((LibraryTap) -> Unit)?,
    /** Null: may not. */
    onSave: ((genres: List<String>?, tags: List<String>?, asFound: Boolean) -> Unit)?,
) {
    val genres = work.genres.distinct().map { About(genreName(it), LibraryTap.Genre(it), BookGroupTags.genre(it)) }
    val names = genres.map { it.name.lowercase() }.toSet()
    // A tag that only repeats a genre says nothing new.
    val all =
        genres + work.tags
            .distinct()
            .filterNot { it.lowercase() in names }
            .map { About(it, LibraryTap.Tag(it), BookGroupTags.tag(it)) }
    if (all.isEmpty() && onSave == null) return
    var open by rememberSaveable { mutableStateOf(false) }
    var editing by rememberSaveable { mutableStateOf(false) }
    Column(Modifier.testTag(BookGroupTags.ABOUT)) {
        HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
        Row(Modifier.fillMaxWidth().heightIn(min = 48.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(stringResource(R.string.about_genres_tags), style = MaterialTheme.typography.titleSmall, modifier = Modifier.weight(1f))
            if (onSave != null) {
                IconButton(onClick = { editing = true }, enabled = !offline, modifier = Modifier.testTag(BookGroupTags.EDIT)) {
                    Icon(Icons.Filled.Edit, contentDescription = stringResource(R.string.about_edit))
                }
            }
        }
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), itemVerticalAlignment = Alignment.CenterVertically) {
            (if (open) all else all.take(FIRST_ABOUT)).forEach { entry ->
                AssistChip(
                    onClick = { onTap?.invoke(entry.tap) },
                    label = { Text(entry.name) },
                    modifier = Modifier.testTag(entry.tag),
                )
            }
            if (all.size > FIRST_ABOUT) {
                TextButton(onClick = { open = !open }, modifier = Modifier.testTag(BookGroupTags.ABOUT_MORE)) {
                    Text(
                        if (open) {
                            stringResource(R.string.filter_less)
                        } else {
                            stringResource(R.string.tags_more, all.size - FIRST_ABOUT)
                        },
                    )
                }
            }
        }
    }
    if (editing && onSave != null) {
        AboutSheet(work, saving, offline, onSave) { editing = false }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun AboutSheet(
    work: WorkDetail,
    saving: AboutSave,
    offline: Boolean,
    onSave: (genres: List<String>?, tags: List<String>?, asFound: Boolean) -> Unit,
    onDismiss: () -> Unit,
) {
    // Stored while the sheet was open (also before the screen was recreated): it closes.
    val opened = rememberSaveable { saving.done }
    LaunchedEffect(saving.done) { if (saving.done > opened) onDismiss() }
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)) {
        AboutSheetContent(work.genres, work.tags, saving, offline, onSave, onDismiss)
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun AboutSheetContent(
    genresNow: List<String>,
    tagsNow: List<String>,
    saving: AboutSave,
    offline: Boolean,
    onSave: (genres: List<String>?, tags: List<String>?, asFound: Boolean) -> Unit,
    onCancel: () -> Unit,
    modifier: Modifier = Modifier,
) {
    var genres by rememberSaveable { mutableStateOf(ArrayList(genresNow)) }
    var tags by rememberSaveable { mutableStateOf(ArrayList(tagsNow)) }
    var typed by rememberSaveable { mutableStateOf("") }
    val byName = Collator.getInstance(LocalConfiguration.current.locales[0])
    val offered =
        (GENRE_SLUGS + genres.filterNot { it in GENRE_SLUGS })
            .map { it to genreName(it) }
            .sortedWith(compareBy(byName) { it.second })

    fun add() {
        val tag = typed.trim()
        if (tag.isEmpty() || tag.length > MAX_TAG_LENGTH || tags.size >= MAX_TAGS) return
        if (tags.none { asciiLower(it) == asciiLower(tag) }) tags = ArrayList(tags + tag)
        typed = ""
    }

    val ready = !saving.busy && !offline
    Column(
        modifier
            .fillMaxWidth()
            .imePadding()
            .padding(horizontal = 16.dp)
            .testTag(BookGroupTags.SHEET),
    ) {
        Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState())) {
            Text(stringResource(R.string.about_genres_tags), style = MaterialTheme.typography.titleMedium)
            Text(stringResource(R.string.about_for_everyone), style = MaterialTheme.typography.bodySmall)
            Text(
                stringResource(R.string.about_genre_limit, MAX_GENRES),
                style = MaterialTheme.typography.labelMedium,
                modifier = Modifier.padding(top = 12.dp),
            )
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                offered.forEach { (slug, name) ->
                    val on = slug in genres
                    FilterChip(
                        selected = on,
                        enabled = on || genres.size < MAX_GENRES,
                        onClick = { genres = ArrayList(if (on) genres - slug else genres + slug) },
                        label = { Text(name) },
                        modifier = Modifier.testTag(BookGroupTags.editGenre(slug)),
                    )
                }
            }
            Text(
                stringResource(R.string.about_tag_limit, MAX_TAGS.toString()),
                style = MaterialTheme.typography.labelMedium,
                modifier = Modifier.padding(top = 12.dp),
            )
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                tags.forEach { tag ->
                    val remove = stringResource(R.string.about_remove_tag, tag)
                    InputChip(
                        selected = false,
                        onClick = { tags = ArrayList(tags - tag) },
                        label = { Text(tag) },
                        trailingIcon = { Icon(Icons.Filled.Close, contentDescription = remove) },
                        modifier = Modifier.testTag(BookGroupTags.removeTag(tag)),
                    )
                }
            }
            Row(verticalAlignment = Alignment.CenterVertically) {
                OutlinedTextField(
                    value = typed,
                    onValueChange = { typed = it.take(MAX_TAG_LENGTH) },
                    singleLine = true,
                    enabled = tags.size < MAX_TAGS,
                    label = { Text(stringResource(R.string.about_add_tag)) },
                    modifier = Modifier.weight(1f).testTag(BookGroupTags.TAG_NAME),
                )
                TextButton(
                    onClick = ::add,
                    enabled = typed.isNotBlank() && tags.size < MAX_TAGS,
                    modifier = Modifier.testTag(BookGroupTags.TAG_ADD),
                ) {
                    Text(stringResource(R.string.ok))
                }
            }
        }
        saving.error?.let { Text(it.message(), color = MaterialTheme.colorScheme.error) }
        if (offline) Text(stringResource(R.string.needs_server), style = MaterialTheme.typography.labelSmall)
        FlowRow(
            Modifier.fillMaxWidth().padding(vertical = 12.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End),
        ) {
            TextButton(onClick = { onSave(null, null, true) }, enabled = ready, modifier = Modifier.testTag(BookGroupTags.AS_FOUND)) {
                Text(stringResource(R.string.about_as_found))
            }
            TextButton(onClick = onCancel, modifier = Modifier.testTag(BookGroupTags.CANCEL)) { Text(stringResource(R.string.cancel)) }
            Button(
                onClick = {
                    add()
                    // Only what changed: a field that is sent is locked against the automatic matching.
                    onSave(
                        genres.toList().takeIf { it != genresNow },
                        tags.toList().takeIf { it != tagsNow },
                        false,
                    )
                },
                enabled = ready,
                modifier = Modifier.testTag(BookGroupTags.SAVE),
            ) {
                Text(stringResource(R.string.about_save))
            }
        }
    }
}
