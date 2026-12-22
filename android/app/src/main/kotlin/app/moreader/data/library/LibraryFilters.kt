package app.moreader.data.library

import app.moreader.data.account.AccountSettingsRepository
import app.moreader.data.account.SettingsChange
import app.moreader.data.api.ApiException
import app.moreader.data.api.ApiJson
import app.moreader.data.api.BadResponseException
import app.moreader.data.api.GenreCountDto
import app.moreader.data.api.MoreaderApi
import app.moreader.data.db.JournalCacheEntity
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.sync.LibraryVisibilityRepository
import app.moreader.data.sync.MyLibrary
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.serialization.builtins.ListSerializer
import java.io.IOException

/** A genre to choose, and how many books have it. */
data class GenreCount(
    val slug: String,
    val count: Long,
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
)

/** The account's default filter and what there is to filter by. Nothing here waits for the network but [refresh]. */
interface LibraryFilters {
    /** The default the account keeps, without "On this phone", which is this device's. */
    val saved: Flow<LibraryFilter>

    val options: Flow<FilterOptions>

    suspend fun save(filter: LibraryFilter)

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
    private val serializer = ListSerializer(GenreCountDto.serializer())

    override val saved: Flow<LibraryFilter> =
        settings.settings.map { it?.libraryFilter?.toFilter() ?: LibraryFilter.NONE }.distinctUntilChanged()

    /** What the server last said the genres are; null until a server with `GET /genres` answered. */
    private val answered: Flow<List<GenreCount>?> =
        db.journal().observeCache(serverId, KEY).map { row ->
            row
                ?.let { runCatching { ApiJson.decodeFromString(serializer, it.json) }.getOrNull() }
                ?.map { GenreCount(it.slug, it.count) }
        }

    override val options: Flow<FilterOptions> =
        combine(
            answered,
            db.library().observeGenres(serverId),
            db.library().observeLanguages(serverId),
            visibility.observeLibraries(),
            db.library().observeMayIdentify(serverId),
        ) { server, cached, languages, libraries, mayIdentify ->
            FilterOptions(
                // Without the server's list: what the cached books have.
                genres = server ?: countGenres(cached),
                languages = languages,
                libraries = libraries,
                mayIdentify = admin || mayIdentify,
                canSaveDefault = server != null,
            )
        }

    override suspend fun save(filter: LibraryFilter) = settings.save(SettingsChange(libraryFilter = filter.copy(onPhone = false)))

    override suspend fun refresh() {
        quietly {
            val genres = api.genres()
            db.journal().upsertCache(JournalCacheEntity(serverId, KEY, ApiJson.encodeToString(serializer, genres), clock()))
        }
        quietly { visibility.refresh() }
    }

    private suspend fun quietly(block: suspend () -> Unit) {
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
        const val KEY = "genres"
    }
}
