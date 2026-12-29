package app.moreader.ui.library

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.Saver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.data.api.ApiJson
import app.moreader.data.library.EBOOK_KINDS
import app.moreader.data.library.FilterOptions
import app.moreader.data.library.FilterStatus
import app.moreader.data.library.LibraryFilter
import app.moreader.data.library.TagChoice
import app.moreader.data.model.ItemKind
import app.moreader.ui.common.genreName
import app.moreader.ui.common.label
import java.text.Collator
import java.util.Locale

object FilterTags {
    const val SHEET = "filter-sheet"
    const val APPLY = "filter-apply"
    const val DEFAULT = "filter-make-default"
    const val CLEAR = "filter-clear"
    const val LINE = "filter-line"
    const val LINE_CLEAR = "filter-line-clear"
    const val BACK_TO_DEFAULT = "filter-back-to-default"
    const val ON_PHONE = "filter-on-phone"
    const val SHOW_HIDDEN = "filter-show-hidden"
    const val NEEDS_REVIEW = "filter-needs-review"

    fun format(kind: ItemKind) = "filter-format-${kind.wire}"

    fun genre(slug: String) = "filter-genre-$slug"

    const val ALL_GENRES = "filter-genres-all"

    fun status(status: FilterStatus) = "filter-status-${status.wire}"

    fun library(id: Long) = "filter-library-$id"

    fun language(code: String) = "filter-language-$code"
}

private val FORMATS = listOf(ItemKind.Epub, ItemKind.Pdf, ItemKind.Audio, ItemKind.Comic, ItemKind.Mobi, ItemKind.Fb2)

/** What is being read first: it is asked for most. */
private val STATUSES = listOf(FilterStatus.Reading, FilterStatus.NotStarted, FilterStatus.Finished, FilterStatus.Abandoned)

/** How many genres are listed before "Show all". */
private const val FIRST_GENRES = 8

@Composable
private fun formatName(kind: ItemKind): String =
    when (kind) {
        ItemKind.Audio -> stringResource(R.string.filter_audio)
        ItemKind.Comic -> stringResource(R.string.filter_comic)
        else -> kind.label()
    }

@Composable
internal fun statusName(status: FilterStatus): String =
    stringResource(
        when (status) {
            FilterStatus.NotStarted -> R.string.status_not_started
            FilterStatus.Reading -> R.string.status_reading
            FilterStatus.Finished -> R.string.status_finished
            FilterStatus.Abandoned -> R.string.status_abandoned
        },
    )

@Composable
internal fun languageName(code: String): String {
    val locale = LocalConfiguration.current.locales[0]
    val name = Locale.forLanguageTag(code).getDisplayName(locale)
    return name.ifEmpty { code }.replaceFirstChar { it.titlecase(locale) }
}

/** What is on, in words and in the order of the sheet: "Reading, EPUB, Fantasy". */
@Composable
fun filterNames(
    filter: LibraryFilter,
    options: FilterOptions,
): String {
    val names = mutableListOf<String>()
    // In the order of the sheet.
    filter.rule?.let { names += it.name }
    filter.shelves
        .map(options::shelfName)
        .sorted()
        .forEach { names += it }
    if (filter.onPhone) names += stringResource(R.string.phone_chip)
    STATUSES.filter { it in filter.statuses }.forEach { names += statusName(it) }
    val ebook = options.shelved && filter.formats.any { it in EBOOK_KINDS }
    if (ebook) names += stringResource(R.string.kind_ebook)
    filter.formats
        .sorted()
        .filterNot { ebook && it in EBOOK_KINDS }
        .forEach { names += formatName(it) }
    filter.genres.sorted().forEach { names += genreName(it) }
    filter.tags.sorted().forEach { names += it }
    filter.languages.sorted().forEach { names += languageName(it) }
    filter.libraries.sorted().forEach { id -> names += options.libraries.firstOrNull { it.id == id }?.name ?: "#$id" }
    if (filter.showHidden) names += stringResource(R.string.filter_show_hidden)
    if (filter.needsReview) names += stringResource(R.string.detail_needs_review)
    return names.joinToString(", ")
}

/**
 * The thin line that says why books are missing: the filters that are on, "Clear", and "Back to default" when they are
 * not the default. Nothing when neither applies.
 */
@Composable
fun ActiveFilterLine(
    filter: LibraryFilter,
    changed: Boolean,
    options: FilterOptions,
    onClear: () -> Unit,
    onBackToDefault: () -> Unit,
    modifier: Modifier = Modifier,
    /** Some stored books lack what a genre or language filter looks at. */
    unchecked: Boolean = false,
) {
    if (filter.count == 0 && !changed && !filter.shelfGone) return
    Row(
        modifier.fillMaxWidth().padding(start = 16.dp, end = 4.dp).testTag(FilterTags.LINE),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(
                filterNames(filter, options),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            if (filter.shelfGone) {
                Text(
                    stringResource(R.string.shelf_gone),
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.error,
                )
            }
            if (unchecked) {
                Text(
                    stringResource(R.string.filter_unchecked),
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.error,
                )
            }
        }
        if (filter.count > 0 || filter.shelfGone) {
            TextButton(onClick = onClear, modifier = Modifier.testTag(FilterTags.LINE_CLEAR)) {
                Text(stringResource(R.string.filter_clear))
            }
        }
        if (changed) {
            TextButton(onClick = onBackToDefault, modifier = Modifier.testTag(FilterTags.BACK_TO_DEFAULT)) {
                Text(stringResource(R.string.filter_back_to_default))
            }
        }
    }
}

internal val FILTER_SAVER =
    Saver<LibraryFilter, String>(
        save = { ApiJson.encodeToString(LibraryFilter.serializer(), it) },
        restore = { ApiJson.decodeFromString(LibraryFilter.serializer(), it) },
    )

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun FilterSheet(
    filter: LibraryFilter,
    options: FilterOptions,
    /** There are books of one's own on this phone, or downloads, to ask for. */
    hasPhone: Boolean,
    canHide: Boolean,
    /** Null in the settings, where the sheet only changes the default. */
    onApply: ((LibraryFilter) -> Unit)?,
    onMakeDefault: (LibraryFilter) -> Unit,
    onDismiss: () -> Unit,
    shelves: ShelfSheetActions = ShelfSheetActions(),
    foundTags: List<TagChoice>? = null,
    offline: Boolean = false,
) {
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)) {
        if (options.shelved) {
            ShelfFilterContent(filter, options, hasPhone, canHide, onApply, onMakeDefault, shelves, foundTags, offline)
        } else {
            FilterSheetContent(filter, options, hasPhone, canHide, onApply, onMakeDefault)
        }
    }
}

/** The groups and the buttons. What is ticked here counts only once a button says so. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun FilterSheetContent(
    filter: LibraryFilter,
    options: FilterOptions,
    hasPhone: Boolean,
    canHide: Boolean,
    onApply: ((LibraryFilter) -> Unit)?,
    onMakeDefault: (LibraryFilter) -> Unit,
    modifier: Modifier = Modifier,
) {
    var draft by rememberSaveable(stateSaver = FILTER_SAVER) { mutableStateOf(filter) }

    fun <T> Set<T>.toggled(value: T) = if (value in this) this - value else this + value
    Column(modifier.fillMaxWidth().testTag(FilterTags.SHEET)) {
        Column(
            Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()).padding(horizontal = 16.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            // What changes most often comes first, what is set once and forgotten last (ADR 0023, amendment of 2026-12-29).
            if (hasPhone) {
                Chip(stringResource(R.string.phone_chip), draft.onPhone, FilterTags.ON_PHONE) {
                    draft = draft.copy(onPhone = !draft.onPhone)
                }
            }
            Group(R.string.filter_status) {
                STATUSES.forEach { status ->
                    Chip(statusName(status), status in draft.statuses, FilterTags.status(status)) {
                        draft = draft.copy(statuses = draft.statuses.toggled(status))
                    }
                }
            }
            Group(R.string.filter_format) {
                FORMATS.forEach { kind ->
                    Chip(formatName(kind), kind in draft.formats, FilterTags.format(kind)) {
                        draft = draft.copy(formats = draft.formats.toggled(kind))
                    }
                }
            }
            GenreGroup(options.genres.map { it.slug to it.count }, draft.genres) { slug ->
                draft = draft.copy(genres = draft.genres.toggled(slug))
            }
            val languages = (options.languages + draft.languages).distinct()
            if (languages.isNotEmpty()) {
                Group(R.string.filter_language) {
                    languages.forEach { code ->
                        Chip(languageName(code), code in draft.languages, FilterTags.language(code)) {
                            draft = draft.copy(languages = draft.languages.toggled(code))
                        }
                    }
                }
            }
            if (options.libraries.size > 1 || draft.libraries.isNotEmpty()) {
                Group(R.string.filter_library) {
                    options.libraries.forEach { library ->
                        Chip(library.name, library.id in draft.libraries, FilterTags.library(library.id)) {
                            draft = draft.copy(libraries = draft.libraries.toggled(library.id))
                        }
                    }
                }
            }
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                if (canHide) {
                    Chip(stringResource(R.string.filter_show_hidden), draft.showHidden, FilterTags.SHOW_HIDDEN) {
                        draft = draft.copy(showHidden = !draft.showHidden)
                    }
                }
                if (options.mayIdentify || draft.needsReview) {
                    Chip(stringResource(R.string.detail_needs_review), draft.needsReview, FilterTags.NEEDS_REVIEW) {
                        draft = draft.copy(needsReview = !draft.needsReview)
                    }
                }
            }
        }
        FlowRow(
            Modifier.fillMaxWidth().padding(16.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End),
        ) {
            TextButton(onClick = { draft = LibraryFilter.NONE }, modifier = Modifier.testTag(FilterTags.CLEAR)) {
                Text(stringResource(R.string.filter_clear))
            }
            if (options.canSaveDefault || onApply == null) {
                OutlinedButton(onClick = { onMakeDefault(draft) }, modifier = Modifier.testTag(FilterTags.DEFAULT)) {
                    Text(stringResource(R.string.filter_make_default))
                }
            }
            if (onApply != null) {
                Button(onClick = { onApply(draft) }, modifier = Modifier.testTag(FilterTags.APPLY)) {
                    Text(stringResource(R.string.filter_apply))
                }
            }
        }
    }
}

/**
 * The genres: those of most books and the ticked ones, and all of them by name after "Show all". A genre that is ticked
 * is listed even when no book has it any more, so that it can be unticked.
 */
@Composable
private fun GenreGroup(
    genres: List<Pair<String, Long>>,
    ticked: Set<String>,
    onToggle: (String) -> Unit,
) {
    val rows = genres + (ticked - genres.map { it.first }.toSet()).map { it to 0L }
    if (rows.isEmpty()) return
    var all by rememberSaveable { mutableStateOf(false) }
    // The ones that were ticked when the sheet opened: unticking one does not take it away.
    val kept = rememberSaveable { ticked.toList() }
    val most = rows.sortedByDescending { it.second }
    val shown =
        if (all) {
            val byName = Collator.getInstance(LocalConfiguration.current.locales[0])
            rows.map { it to genreName(it.first) }.sortedWith(compareBy(byName) { it.second }).map { it.first }
        } else {
            most.take(FIRST_GENRES) + most.drop(FIRST_GENRES).filter { it.first in ticked || it.first in kept }
        }
    Group(R.string.filter_genre) {
        shown.forEach { (slug, count) ->
            Chip("${genreName(slug)} ($count)", slug in ticked, FilterTags.genre(slug)) { onToggle(slug) }
        }
        if (rows.size > FIRST_GENRES) {
            TextButton(onClick = { all = !all }, modifier = Modifier.testTag(FilterTags.ALL_GENRES)) {
                Text(stringResource(if (all) R.string.show_less else R.string.show_all))
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Group(
    title: Int,
    content: @Composable () -> Unit,
) {
    Text(stringResource(title), style = MaterialTheme.typography.titleSmall, modifier = Modifier.padding(top = 8.dp))
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) { content() }
}

@Composable
private fun Chip(
    label: String,
    selected: Boolean,
    tag: String,
    onClick: () -> Unit,
) {
    FilterChip(selected = selected, onClick = onClick, label = { Text(label) }, modifier = Modifier.testTag(tag))
}
