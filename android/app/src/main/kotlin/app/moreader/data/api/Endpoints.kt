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

    val all = listOf(info, login, logout, me, listWorks, getWork, getCover, listContinue)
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
        )
}
