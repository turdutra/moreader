package app.moreader.api

import app.moreader.data.api.ApiSchemas
import app.moreader.data.api.Endpoints
import app.moreader.data.api.PatchFields
import app.moreader.data.model.ContributorRole
import app.moreader.data.model.ItemKind
import app.moreader.data.model.ReadFormat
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
    /** Fields of a wire type the server is adding (the app has them with a default): schema name to field names. */
    private val pendingServerFields = mapOf("ChangesInfo" to setOf("resync"))

    // TEMPORARY (ADR 0020): the server side of reader 2 is built in parallel and is not in openapi.json yet.
    // Remove these two sets after the server merge: the tests below then check the operations and schemas like all others.
    private val pendingServerOperations =
        setOf(
            "create_item_annotation",
            "update_annotation",
            "delete_annotation",
            "export_work_annotations",
            "list_dictionaries",
            "download_dictionary",
        )
    private val pendingServerSchemas = setOf("AnnotationInfo", "CreateAnnotationRequest", "UpdateAnnotationRequest", "DictionaryInfo")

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
                if (endpoint.operationId in pendingServerOperations) continue // TEMPORARY, ADR 0020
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
                if (name in pendingServerSchemas) continue // TEMPORARY, ADR 0020
                problems += "schema $name is gone"
                continue
            }
            val (properties, required) = flatten(schema)
            val known = (0 until descriptor.elementsCount).map(descriptor::getElementName)

            for (i in 0 until descriptor.elementsCount) {
                val field = descriptor.getElementName(i)
                val prop = properties[field]
                if (prop == null) {
                    // A field the server is about to send (agreed in ADR 0015): the app reads it when it is there and
                    // works without it, so it must have a default. Once the schema has it, this exception is not used.
                    if (field in pendingServerFields[name].orEmpty() && descriptor.isElementOptional(i)) continue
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

    @Test fun `the fields of the PATCH bodies the app sends exist`() {
        val bodies =
            mapOf(
                "UpdateReadRequest" to PatchFields.read,
                "UpdateCollectionRequest" to PatchFields.collection,
                "UpdateBookmarkRequest" to PatchFields.bookmark,
                "UpdateAnnotationRequest" to PatchFields.annotation,
            )
        val problems = mutableListOf<String>()
        for ((name, fields) in bodies) {
            if (name in pendingServerSchemas && name !in schemas) continue // TEMPORARY, ADR 0020
            val declared = schemas[name]
                ?.jsonObject
                ?.get("properties")
                ?.jsonObject
                ?.keys
                .orEmpty()
            for (f in fields - declared) problems += "$name.$f is not in the schema"
        }
        assertTrue(problems.joinToString("\n"), problems.isEmpty())
    }

    @Test fun `every operation of the offline feature set is one the app declares`() {
        // The outbox kinds map to these operations; a renamed or removed one fails the first test above, and one that is
        // left out of Endpoints.all fails this one.
        val offline =
            setOf(
                "get_my_changes",
                "list_progress",
                "put_progress",
                "put_my_review",
                "delete_my_review",
                "create_read",
                "update_read",
                "delete_read",
                "create_collection",
                "update_collection",
                "delete_collection",
                "move_collection",
                "set_collection_order",
                "add_collection_works",
                "remove_collection_work",
                "list_collection_works",
                "hide_works",
                "unhide_work",
                "create_item_bookmark",
                "update_bookmark",
                "delete_bookmark",
                "add_listening",
                "get_file_content",
                "list_item_pages",
            )
        val declared = Endpoints.all.map { it.operationId }.toSet()
        assertTrue("missing from Endpoints.all: ${offline - declared}", declared.containsAll(offline))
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
                "ReadFormat" to ReadFormat.entries - ReadFormat.Unknown,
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

    /** The properties and required names of a schema, with `allOf` members (by `$ref` or inline) merged in. */
    private fun flatten(schema: JsonObject): Pair<Map<String, JsonElement>, Set<String>> {
        val properties = mutableMapOf<String, JsonElement>()
        val required = mutableSetOf<String>()

        fun add(s: JsonObject) {
            s["properties"]?.jsonObject?.let { properties += it }
            s["required"]?.jsonArray?.forEach { required += it.jsonPrimitive.content }
            for (part in s["allOf"]?.jsonArray.orEmpty()) {
                val member = part.jsonObject
                val ref = member["\$ref"]?.jsonPrimitive?.content?.substringAfterLast('/')
                add(if (ref != null) schemas.getValue(ref).jsonObject else member)
            }
        }
        add(schema)
        return properties to required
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
