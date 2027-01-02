package app.moreader.feature.reader.prefs

import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.stringPreferencesKey
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.map
import kotlinx.serialization.SerializationException
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.Json

/** Where the reader preferences live. One set per device, shared by every book. */
interface ReaderPrefsStore {
    val prefs: Flow<ReaderPrefs>

    /** Changes the general settings. */
    suspend fun update(transform: (ReaderPrefs) -> ReaderPrefs)

    /** The general settings and those of single books. */
    val scoped: Flow<ScopedPrefs> get() = prefs.map { ScopedPrefs(it) }

    /** Changes what [book] is shown with: its own settings when it has them, else the general ones. */
    suspend fun updateFor(
        book: String,
        transform: (ReaderPrefs) -> ReaderPrefs,
    ) = update(transform)

    /** "Only for this book" switched. */
    suspend fun setOwn(
        book: String,
        own: Boolean,
    ) = Unit
}

/** A DataStore file holding the preferences as one JSON text. Unreadable content gives the defaults. */
class DataStoreReaderPrefsStore(
    private val dataStore: DataStore<Preferences>,
) : ReaderPrefsStore {
    override val prefs: Flow<ReaderPrefs> = dataStore.data.map { decode(it[KEY]) }

    override val scoped: Flow<ScopedPrefs> = dataStore.data.map { ScopedPrefs(decode(it[KEY]), decodeBooks(it[BOOKS])) }

    override suspend fun updateFor(
        book: String,
        transform: (ReaderPrefs) -> ReaderPrefs,
    ) = edit { it.update(book, transform(it.of(book)).normalized()) }

    override suspend fun setOwn(
        book: String,
        own: Boolean,
    ) = edit { it.setOwn(book, own) }

    private suspend fun edit(change: (ScopedPrefs) -> ScopedPrefs) {
        dataStore.edit { stored ->
            val next = change(ScopedPrefs(decode(stored[KEY]), decodeBooks(stored[BOOKS])))
            stored[KEY] = JSON.encodeToString(ReaderPrefs.serializer(), next.general.normalized())
            stored[BOOKS] = JSON.encodeToString(ListSerializer(BookTypography.serializer()), next.books)
        }
    }

    override suspend fun update(transform: (ReaderPrefs) -> ReaderPrefs) {
        dataStore.edit { stored ->
            stored[KEY] = JSON.encodeToString(ReaderPrefs.serializer(), transform(decode(stored[KEY])).normalized())
        }
    }

    internal companion object {
        val KEY = stringPreferencesKey("reader_prefs_v1")
        val BOOKS = stringPreferencesKey("reader_book_prefs_v1")

        fun decodeBooks(text: String?): List<BookTypography> =
            if (text == null) {
                emptyList()
            } else {
                try {
                    JSON
                        .decodeFromString(ListSerializer(BookTypography.serializer()), text)
                        .map { it.copy(prefs = it.prefs.normalized()) }
                        .takeLast(ScopedPrefs.MAX_BOOKS)
                } catch (_: SerializationException) {
                    emptyList()
                } catch (_: IllegalArgumentException) {
                    emptyList()
                }
            }

        // Unknown keys are ignored and missing ones take their defaults, so a later or earlier app
        // version can read what another wrote.
        val JSON =
            Json {
                ignoreUnknownKeys = true
                coerceInputValues = true
                encodeDefaults = true
            }

        fun decode(text: String?): ReaderPrefs =
            if (text == null) {
                ReaderPrefs()
            } else {
                try {
                    JSON.decodeFromString(ReaderPrefs.serializer(), text).normalized()
                } catch (_: SerializationException) {
                    ReaderPrefs()
                } catch (_: IllegalArgumentException) {
                    ReaderPrefs()
                }
            }
    }
}
