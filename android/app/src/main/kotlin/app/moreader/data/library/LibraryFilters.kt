package app.moreader.data.library

import app.moreader.data.account.AccountSettingsRepository
import app.moreader.data.account.SettingsChange
import app.moreader.data.api.ApiException
import app.moreader.data.api.ApiJson
import app.moreader.data.api.BadResponseException
import app.moreader.data.api.FacetsDto
import app.moreader.data.api.MoreaderApi
import app.moreader.data.db.JournalCacheEntity
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.fonts.FontRepository
import app.moreader.data.sync.LibraryVisibilityRepository
import app.moreader.data.sync.MyLibrary
import app.moreader.data.words.WordRepository
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.withContext
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.builtins.serializer
import java.io.IOException

/** A genre to choose, and how many books have it. */
data class GenreCount(
    val slug: String,
    val count: Long,
)

/** A tag to choose, and how many books have it. */
data class TagChoice(
    val tag: String,
    val count: Long,
)

/** A shelf as the filter and the book pages offer it (ADR 0036); [name] is its path. */
data class ShelfChoice(
    val id: Long,
    val name: String,
    val count: Int,
    /** A reading list: it keeps an order. */
    val ordered: Boolean = false,
    /** The folder it is inside, if it is: it is then shown by its path. */
    val parentId: Long? = null,
)

/** A smart folder: a filter kept under a name. */
data class SavedFilter(
    val id: Long,
    val name: String,
    val json: String,
)

/** What the filter sheet offers. */
data class FilterOptions(
    val genres: List<GenreCount> = emptyList(),
    val languages: List<String> = emptyList(),
    val libraries: List<MyLibrary> = emptyList(),
    /** Who may identify books may filter by "Needs review" (ADR 0022). */
    val mayIdentify: Boolean = false,
    /** The server keeps a default filter (an older one has nowhere to put it). */
    val canSaveDefault: Boolean = false,
    /** The server knows every sort and filters and keeps a default sort (an older one does not). */
    val newServer: Boolean = false,
    /** The server has shelves and one filter (ADR 0036). */
    val shelved: Boolean = false,
    val shelves: List<ShelfChoice> = emptyList(),
    val saved: List<SavedFilter> = emptyList(),
    /** The tags of most books. */
    val tags: List<TagChoice> = emptyList(),
    /** How often this reader filtered by each shelf and genre on this phone, by [useKey]. */
    val uses: Map<String, Int> = emptyMap(),
) {
    fun shelfName(id: Long): String = shelves.firstOrNull { it.id == id }?.name ?: "#$id"

    companion object {
        fun useKey(shelf: Long) = "shelf:$shelf"

        fun useKey(genre: String) = "genre:$genre"
    }
}

/** The account's default filter and what there is to filter by. Nothing here waits for the network but [refresh]. */
interface LibraryFilters {
    /** The default the account keeps, without "On this phone", which is this device's. */
    val saved: Flow<LibraryFilter>

    val options: Flow<FilterOptions>

    /** The account's default sort. */
    val savedSort: Flow<LibrarySort>

    suspend fun saveSort(sort: LibrarySort)

    /** Whether the server lists books and series together (ADR 0034); null until it has said. Kept for offline. */
    val entries: Flow<Boolean?> get() = flowOf(false)

    suspend fun save(filter: LibraryFilter)

    /** Whether the server has shelves (ADR 0036); null until it has said. Kept for offline. */
    val shelved: Flow<Boolean?> get() = flowOf(false)

    /** The tags that contain [query]: as the server says, else among those the phone knows. */
    suspend fun findTags(query: String): List<TagChoice> = emptyList()

    /** Asks the server for what there is to choose; silent when it cannot. */
    suspend fun refresh()
}

class AccountLibraryFilters(
    private val settings: AccountSettingsRepository,
    private val api: MoreaderApi,
    private val db: MoreaderDatabase,
    private val serverId: Long,
    private val visibility: LibraryVisibilityRepository,
    private val admin: Boolean,
    private val clock: () -> Long = System::currentTimeMillis,
) : LibraryFilters {
    override val saved: Flow<LibraryFilter> =
        settings.settings.map { it?.libraryFilter?.toFilter() ?: LibraryFilter.NONE }.distinctUntilChanged()

    /** What the server last said there is to choose; null until a server with `GET /facets` answered. */
    private val answered: Flow<FacetsDto?> =
        db.journal().observeCache(serverId, KEY).map { row ->
            row?.let { runCatching { ApiJson.decodeFromString(FacetsDto.serializer(), it.json) }.getOrNull() }
        }

    override val savedSort: Flow<LibrarySort> =
        settings.settings.map { LibrarySort.parse(it?.librarySort) }.distinctUntilChanged()

    override suspend fun saveSort(sort: LibrarySort) = settings.save(SettingsChange(librarySort = sort.wire))

    override val shelved: Flow<Boolean?> =
        db
            .journal()
            .observeCache(serverId, SHELVES_KEY)
            .map { it?.json?.toBooleanStrictOrNull() }
            .distinctUntilChanged()

    private val basics: Flow<FilterOptions> =
        combine(
            answered,
            db.library().observeGenres(serverId),
            db.library().observeLanguages(serverId),
            visibility.observeLibraries(),
            db.library().observeMayIdentify(serverId),
        ) { server, cached, languages, libraries, mayIdentify ->
            FilterOptions(
                // Without the server's list: what the cached books have.
                genres = server?.genres?.map { GenreCount(it.slug, it.count) } ?: countGenres(cached),
                languages = server?.languages?.map { it.code } ?: languages,
                libraries = libraries,
                mayIdentify = admin || mayIdentify,
                canSaveDefault = server != null,
                newServer = server != null,
                tags = server?.tags?.map { TagChoice(it.tag, it.count) }.orEmpty(),
            )
        }

    override val options: Flow<FilterOptions> =
        combine(basics, shelved) { options, has ->
            if (has != true) {
                options
            } else {
                options.copy(shelved = true, tags = options.tags.ifEmpty { knownTags() })
            }
        }

    /** The tags of the books whose page was opened: what there is without the server's list. */
    private suspend fun knownTags(): List<TagChoice> =
        withContext(Dispatchers.Default) {
            val strings = ListSerializer(String.serializer())
            val names = HashMap<String, String>()
            val counts = HashMap<String, Long>()
            for (row in db.journal().detailTags(serverId)) {
                for (tag in runCatching { ApiJson.decodeFromString(strings, row.tagsJson) }.getOrDefault(emptyList())) {
                    val key = asciiLower(tag)
                    names.getOrPut(key) { tag }
                    counts[key] = (counts[key] ?: 0) + 1
                }
            }
            counts.entries
                .sortedWith(compareByDescending<Map.Entry<String, Long>> { it.value }.thenBy { it.key })
                .map { TagChoice(names.getValue(it.key), it.value) }
        }

    override suspend fun findTags(query: String): List<TagChoice> {
        quietly { return api.facets(query).tags.map { TagChoice(it.tag, it.count) } }
        val wanted = foldForSort(query)
        return knownTags().filter { wanted in foldForSort(it.tag) }
    }

    override suspend fun save(filter: LibraryFilter) =
        settings.save(
            SettingsChange(
                libraryFilter = filter.copy(onPhone = false),
                shelved = db.journal().cache(serverId, SHELVES_KEY)?.json == "true",
            ),
        )

    override val entries: Flow<Boolean?> =
        db
            .journal()
            .observeCache(serverId, ENTRIES_KEY)
            .map { it?.json?.toBooleanStrictOrNull() }
            .distinctUntilChanged()

    override suspend fun refresh() {
        quietly {
            // Not asked by an older server's app: a server without `features` says false.
            val features = api.info().features
            val has = features?.libraryEntries == true
            db.journal().putCache(JournalCacheEntity(serverId, ENTRIES_KEY, has.toString(), clock()))
            val shelves = features?.shelves == true
            db.journal().putCache(JournalCacheEntity(serverId, SHELVES_KEY, shelves.toString(), clock()))
            val words = features?.words == true
            db.journal().putCache(JournalCacheEntity(serverId, WordRepository.FEATURE_KEY, words.toString(), clock()))
            val fonts = features?.fonts == true
            db.journal().putCache(JournalCacheEntity(serverId, FontRepository.FEATURE_KEY, fonts.toString(), clock()))
        }
        quietly {
            val facets = api.facets()
            db.journal().putCache(JournalCacheEntity(serverId, KEY, ApiJson.encodeToString(FacetsDto.serializer(), facets), clock()))
        }
        quietly { visibility.refresh() }
    }

    private suspend inline fun quietly(block: () -> Unit) {
        try {
            block()
        } catch (e: CancellationException) {
            throw e
        } catch (_: IOException) {
            // offline: what is stored will do
        } catch (_: ApiException) {
            // an older server has no such route
        } catch (_: BadResponseException) {
            // likewise
        }
    }

    private fun countGenres(columns: List<String>) =
        columns
            .flatMap { it.split(',').filter(String::isNotEmpty) }
            .groupingBy { it }
            .eachCount()
            .map { GenreCount(it.key, it.value.toLong()) }
            .sortedWith(compareByDescending<GenreCount> { it.count }.thenBy { it.slug })

    private companion object {
        const val KEY = "facets"
        const val ENTRIES_KEY = "library_entries"
        const val SHELVES_KEY = "shelves"
    }
}
