package app.moreader.data.lang

import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.stringSetPreferencesKey
import kotlinx.coroutines.flow.first

/** The downloads that were asked for and are not there yet, so that they can be started again. */
interface PendingPacks {
    suspend fun all(): Set<LanguagePack>

    suspend fun add(pack: LanguagePack)

    suspend fun remove(pack: LanguagePack)

    /** Sign-out: what one account asked for is not fetched for the next. */
    suspend fun clear()
}

/** Kept while the process lives (tests). */
class MemoryPendingPacks : PendingPacks {
    private val packs = LinkedHashSet<LanguagePack>()

    override suspend fun all(): Set<LanguagePack> = synchronized(packs) { packs.toSet() }

    override suspend fun add(pack: LanguagePack) {
        synchronized(packs) { packs.add(pack) }
    }

    override suspend fun remove(pack: LanguagePack) {
        synchronized(packs) { packs.remove(pack) }
    }

    override suspend fun clear() = synchronized(packs) { packs.clear() }
}

/** Kept across app starts, as `Kind:language`. */
class StoredPendingPacks(
    private val store: DataStore<Preferences>,
) : PendingPacks {
    private val key = stringSetPreferencesKey("pending")

    private fun LanguagePack.stored() = "${kind.name}:$language"

    private fun parse(value: String): LanguagePack? {
        val kind = LanguagePack.Kind.entries.firstOrNull { it.name == value.substringBefore(':') } ?: return null
        return LanguagePack(kind, value.substringAfter(':'))
    }

    override suspend fun all(): Set<LanguagePack> =
        store.data
            .first()[key]
            .orEmpty()
            .mapNotNull(::parse)
            .toSet()

    override suspend fun add(pack: LanguagePack) {
        store.edit { it[key] = it[key].orEmpty() + pack.stored() }
    }

    override suspend fun remove(pack: LanguagePack) {
        store.edit { it[key] = it[key].orEmpty() - pack.stored() }
    }

    override suspend fun clear() {
        store.edit { it.clear() }
    }
}
