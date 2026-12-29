package app.moreader.ui.library

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.data.library.FilterOptions
import app.moreader.data.library.LibraryFilter
import app.moreader.data.library.LibrarySort
import app.moreader.data.library.SortKey

object LibrarySettingsTags {
    const val SCREEN = "library-settings"
    const val SORT = "library-settings-sort"
    const val FILTER = "library-settings-filter"
    const val CHANGE = "library-settings-change"
    const val REMOVE = "library-settings-remove"
}

/**
 * The Library's defaults in one place: how it is sorted and filtered when the app or the web page is opened. Self
 * contained, so that it can move into a menu of its own.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun LibrarySettingsScreen(
    sort: LibrarySort,
    filter: LibraryFilter,
    options: FilterOptions,
    hasPhone: Boolean,
    canHide: Boolean,
    onSort: (LibrarySort) -> Unit,
    onFilter: (LibraryFilter) -> Unit,
    onBack: () -> Unit,
    modifier: Modifier = Modifier,
) {
    var changing by rememberSaveable { mutableStateOf(false) }
    Scaffold(
        modifier = modifier.testTag(LibrarySettingsTags.SCREEN),
        topBar = {
            TopAppBar(
                title = { Text(stringResource(R.string.library_settings)) },
                navigationIcon = {
                    IconButton(onClick = onBack) {
                        Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = stringResource(R.string.back))
                    }
                },
            )
        },
    ) { padding ->
        Column(
            Modifier
                .padding(padding)
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text(stringResource(R.string.library_settings_sort), style = MaterialTheme.typography.titleMedium)
            var choosing by remember { mutableStateOf(false) }
            Box {
                OutlinedButton(onClick = { choosing = true }, modifier = Modifier.testTag(LibrarySettingsTags.SORT)) {
                    Text(sortLabel(sort) + "  ▾")
                }
                DropdownMenu(expanded = choosing, onDismissRequest = { choosing = false }) {
                    SortKey.entries.filter { it != SortKey.Shelf }.forEach { key ->
                        DropdownMenuItem(
                            text = { Text(sortName(key)) },
                            trailingIcon = if (key == sort.key) ({ Text(if (sort.descending) "↓" else "↑") }) else null,
                            onClick = {
                                choosing = false
                                onSort(sort.choose(key))
                            },
                            modifier = Modifier.testTag(SortTags.choice(key.wire)),
                        )
                    }
                }
            }
            Text(stringResource(R.string.library_settings_filter), style = MaterialTheme.typography.titleMedium)
            Text(
                if (filter.count == 0) stringResource(R.string.library_settings_no_filter) else filterNames(filter, options),
                modifier = Modifier.testTag(LibrarySettingsTags.FILTER),
            )
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedButton(onClick = { changing = true }, modifier = Modifier.testTag(LibrarySettingsTags.CHANGE)) {
                    Text(stringResource(R.string.library_settings_change))
                }
                if (filter.count > 0) {
                    TextButton(
                        onClick = { onFilter(LibraryFilter.NONE) },
                        modifier = Modifier.testTag(LibrarySettingsTags.REMOVE),
                    ) { Text(stringResource(R.string.library_settings_remove)) }
                }
            }
        }
    }
    if (changing) {
        FilterSheet(
            filter,
            options,
            hasPhone = hasPhone,
            canHide = canHide,
            onApply = null,
            onMakeDefault = {
                onFilter(it)
                changing = false
            },
            onDismiss = { changing = false },
        )
    }
}
