package app.moreader.ahead

import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.stringSetPreferencesKey
import kotlinx.coroutines.flow.first

/**
 * Which pages of which item were made ready and not opened yet, by their key in the page cache, so that they can go again. A
 * page is written down before it is fetched.
 */
class PreparedPages(
    private val store: DataStore<Preferences>,
) {
    suspend fun all(): Map<Long, Set<String>> =
        store.data
            .first()
            .asMap()
            .keys
            .mapNotNull { it.name.toLongOrNull() }
            .associateWith { of(it) }

    suspend fun of(itemId: Long): Set<String> = store.data.first()[key(itemId)].orEmpty()

    suspend fun add(
        itemId: Long,
        page: String,
    ) {
        store.edit { it[key(itemId)] = it[key(itemId)].orEmpty() + page }
    }

    suspend fun remove(
        itemId: Long,
        pages: Set<String>,
    ) {
        store.edit { stored ->
            val left = stored[key(itemId)].orEmpty() - pages
            if (left.isEmpty()) stored.remove(key(itemId)) else stored[key(itemId)] = left
        }
    }

    suspend fun forget(itemIds: Collection<Long>) {
        if (itemIds.none { of(it).isNotEmpty() }) return
        store.edit { stored -> itemIds.forEach { stored.remove(key(it)) } }
    }

    suspend fun clear() {
        store.edit { it.clear() }
    }

    private fun key(itemId: Long) = stringSetPreferencesKey(itemId.toString())
}
