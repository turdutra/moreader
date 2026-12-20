package app.moreader.data.api

import kotlinx.serialization.descriptors.SerialDescriptor

/** One operation of openapi.json that the app calls. ApiContractTest checks it against the spec. */
data class Endpoint(
    val operationId: String,
    val method: String,
    /** The path template exactly as in openapi.json, e.g. `/api/v1/works/{id}`. */
    val path: String,
    /** Query parameters the app sends; each must be declared by the operation. */
    val query: Set<String> = emptySet(),
)

object Endpoints {
    val info = Endpoint("info", "GET", "/api/v1/info")
    val login = Endpoint("login", "POST", "/api/v1/auth/login")
    val logout = Endpoint("logout", "POST", "/api/v1/auth/logout")
    val me = Endpoint("me", "GET", "/api/v1/auth/me")
    val listWorks = Endpoint("list_works", "GET", "/api/v1/works", setOf("limit", "offset", "q", "kind"))
    val getWork = Endpoint("get_work", "GET", "/api/v1/works/{id}")
    val getCover = Endpoint("get_cover", "GET", "/api/v1/works/{id}/cover", setOf("size"))
    val listContinue = Endpoint("list_continue", "GET", "/api/v1/continue", setOf("limit"))

    val getItem = Endpoint("get_item", "GET", "/api/v1/items/{id}")
    val listItemChapters = Endpoint("list_item_chapters", "GET", "/api/v1/items/{id}/chapters")
    val listItemFiles = Endpoint("list_item_files", "GET", "/api/v1/items/{id}/files")
    val getFileContent = Endpoint("get_file_content", "GET", "/api/v1/files/{id}/content")
    val addListening = Endpoint("add_listening", "POST", "/api/v1/items/{id}/listening")
    val listItemPages = Endpoint("list_item_pages", "GET", "/api/v1/items/{id}/pages")
    val getItemPage = Endpoint("get_item_page", "GET", "/api/v1/items/{id}/pages/{index}", setOf("width"))
    val getProgress = Endpoint("get_progress", "GET", "/api/v1/items/{id}/progress")
    val putProgress = Endpoint("put_progress", "PUT", "/api/v1/items/{id}/progress")
    val listSeries = Endpoint("list_series", "GET", "/api/v1/series", setOf("limit", "offset", "q"))
    val getSeries = Endpoint("get_series", "GET", "/api/v1/series/{id}")
    val listDevices = Endpoint("list_devices", "GET", "/api/v1/auth/devices")

    val all =
        listOf(
            info,
            login,
            logout,
            me,
            listWorks,
            getWork,
            getCover,
            listContinue,
            getItem,
            listItemChapters,
            listItemFiles,
            getFileContent,
            addListening,
            listItemPages,
            getItemPage,
            getProgress,
            putProgress,
            listSeries,
            getSeries,
            listDevices,
        )
}

/** The schema (components/schemas name) each wire type is decoded from or encoded to. */
object ApiSchemas {
    val all: Map<String, SerialDescriptor> =
        mapOf(
            "ServerInfo" to ServerInfoDto.serializer().descriptor,
            "LoginRequest" to LoginRequestDto.serializer().descriptor,
            "LoginResponse" to LoginResponseDto.serializer().descriptor,
            "UserInfo" to UserInfoDto.serializer().descriptor,
            "ContributorInfo" to ContributorDto.serializer().descriptor,
            "SeriesRef" to SeriesRefDto.serializer().descriptor,
            "WorkSummary" to WorkSummaryDto.serializer().descriptor,
            "WorkPage" to WorkPageDto.serializer().descriptor,
            "ItemInfo" to ItemInfoDto.serializer().descriptor,
            "WorkDetail" to WorkDetailDto.serializer().descriptor,
            "ContinueEntry" to ContinueEntryDto.serializer().descriptor,
            "ErrorBody" to ErrorBodyDto.serializer().descriptor,
            "ItemDetail" to ItemDetailDto.serializer().descriptor,
            "ChapterInfo" to ChapterDto.serializer().descriptor,
            "FileInfo" to FileDto.serializer().descriptor,
            "ListeningRequest" to ListeningRequestDto.serializer().descriptor,
            "ListeningInfo" to ListeningInfoDto.serializer().descriptor,
            "PageInfo" to PageInfoDto.serializer().descriptor,
            "PagesResponse" to PagesResponseDto.serializer().descriptor,
            "ProgressInfo" to ProgressInfoDto.serializer().descriptor,
            "PutProgressRequest" to PutProgressRequestDto.serializer().descriptor,
            "ProgressConflict" to ProgressConflictDto.serializer().descriptor,
            "SeriesSummary" to SeriesSummaryDto.serializer().descriptor,
            "SeriesPage" to SeriesPageDto.serializer().descriptor,
            "SeriesWork" to SeriesWorkDto.serializer().descriptor,
            "SeriesDetail" to SeriesDetailDto.serializer().descriptor,
            "DeviceInfo" to DeviceInfoDto.serializer().descriptor,
        )
}
