package app.moreader.api

import app.moreader.data.api.ApiSchemas
import app.moreader.data.api.Endpoints
import app.moreader.data.model.ContributorRole
import app.moreader.data.model.ItemKind
import app.moreader.data.model.ReadStatus
import app.moreader.data.model.ReadingDirection
import app.moreader.data.model.Role
import app.moreader.data.model.WireValue
import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * The Android client is written by hand (android/README.md says why), so this test is what keeps
 * it honest: it reads `../openapi.json`, the contract generated from the server, and fails when an
 * operation the app calls, a query parameter it sends or a field it reads no longer matches.
 * After `just openapi`, run `just android-test`: a failure here says what to change in `data/api`.
 */
@OptIn(ExperimentalSerializationApi::class)
class ApiContractTest {
    private val spec: JsonObject =
        run {
            val file = listOf("../../openapi.json", "../openapi.json").map(::File).first { it.exists() }
            Json.parseToJsonElement(file.readText()).jsonObject
        }
    private val paths = spec.getValue("paths").jsonObject
    private val schemas =
        spec
            .getValue("components")
            .jsonObject
            .getValue("schemas")
            .jsonObject

    @Test fun `every operation the app calls exists with the same method, path and parameters`() {
        val problems = mutableListOf<String>()
        for (endpoint in Endpoints.all) {
            val operation = paths[endpoint.path]?.jsonObject?.get(endpoint.method.lowercase())?.jsonObject
            if (operation == null) {
                problems += "${endpoint.method} ${endpoint.path} is not in openapi.json"
                continue
            }
            val operationId = operation["operationId"]?.jsonPrimitive?.content
            if (operationId != endpoint.operationId) {
                problems += "${endpoint.path}: operationId is $operationId, the app expects ${endpoint.operationId}"
            }
            val declared =
                operation["parameters"]
                    ?.jsonArray
                    .orEmpty()
                    .map { it.jsonObject }
                    .filter { it["in"]?.jsonPrimitive?.content == "query" }
                    .map { it.getValue("name").jsonPrimitive.content }
                    .toSet()
            for (name in endpoint.query - declared) problems += "${endpoint.operationId}: query parameter '$name' is not declared"
        }
        assertTrue(problems.joinToString("\n"), problems.isEmpty())
    }

    @Test fun `wire types match their schemas`() {
        val problems = mutableListOf<String>()
        for ((name, descriptor) in ApiSchemas.all) {
            val schema = schemas[name]?.jsonObject
            if (schema == null) {
                problems += "schema $name is gone"
                continue
            }
            val properties = schema["properties"]?.jsonObject ?: JsonObject(emptyMap())
            val required =
                schema["required"]
                    ?.jsonArray
                    .orEmpty()
                    .map { it.jsonPrimitive.content }
                    .toSet()
            val known = (0 until descriptor.elementsCount).map(descriptor::getElementName)

            for (i in 0 until descriptor.elementsCount) {
                val field = descriptor.getElementName(i)
                val prop = properties[field]
                if (prop == null) {
                    problems += "$name.$field is not in the schema"
                    continue
                }
                // No default in Kotlin means decoding fails when the server leaves it out.
                if (!descriptor.isElementOptional(i) && field !in required) {
                    problems += "$name.$field has no default in the app but the schema does not require it"
                }
                if (isNullable(prop) && !descriptor.getElementDescriptor(i).isNullable) {
                    problems += "$name.$field can be null in the schema but is not nullable in the app"
                }
            }
            // A request the server will reject if a required field is missing.
            if (name.endsWith("Request")) {
                for (field in required - known.toSet()) problems += "$name.$field is required by the server and not sent"
            }
        }
        assertTrue(problems.joinToString("\n"), problems.isEmpty())
    }

    @Test fun `enum values the app knows still exist on the server`() {
        // New server values are fine (they decode to Unknown); a removed or renamed one is not.
        val known =
            mapOf<String, List<WireValue>>(
                "ItemKind" to ItemKind.entries - ItemKind.Unknown,
                "ContributorRole" to ContributorRole.entries - ContributorRole.Unknown,
                "ReadStatus" to ReadStatus.entries - ReadStatus.Unknown,
                "Role" to Role.entries - Role.Unknown,
                "ReadingDirection" to ReadingDirection.entries - ReadingDirection.Unknown,
            )
        val problems = mutableListOf<String>()
        for ((name, values) in known) {
            val spec =
                schemas[name]
                    ?.jsonObject
                    ?.get("enum")
                    ?.jsonArray
                    ?.map { it.jsonPrimitive.content }
                    ?.toSet()
            if (spec == null) {
                problems += "enum $name is gone"
                continue
            }
            for (value in values) if (value.wire !in spec) problems += "$name.${value.wire} no longer exists on the server"
            val newOnServer = spec - values.map { it.wire }.toSet()
            if (newOnServer.isNotEmpty()) println("note: server $name has values the app shows as 'other': $newOnServer")
        }
        assertTrue(problems.joinToString("\n"), problems.isEmpty())
    }

    /** `type: ["string","null"]`, or a `oneOf` with a `{"type":"null"}` branch. */
    private fun isNullable(prop: JsonElement): Boolean {
        val obj = prop.jsonObject
        val type = obj["type"]
        if (type is JsonArray && type.any { (it as? JsonPrimitive)?.content == "null" }) return true
        if (type is JsonPrimitive && type.content == "null") return true
        val oneOf = obj["oneOf"]?.jsonArray ?: return false
        return oneOf.any { isNullable(it) }
    }
}
