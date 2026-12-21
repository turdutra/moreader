package app.moreader.phone

import app.moreader.data.phone.Fingerprint
import app.moreader.support.PhoneFixtures
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.boolean
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.ByteArrayOutputStream
import java.nio.ByteBuffer
import java.nio.ByteOrder

/**
 * The fingerprint is the server's (ADR 0004): `fixtures/phone/expected.json` holds what the scanner computes (its test
 * `phone_fingerprints.rs` checks the same file).
 */
class FingerprintTest {
    @get:Rule val folder = TemporaryFolder()

    private val expected = Json.parseToJsonElement(PhoneFixtures.file("expected.json").readText()).jsonObject

    @Test fun `every fixture file has the fingerprint the server gives it`() {
        val files = expected.getValue("files").jsonObject
        assertTrue(files.size >= 10)
        for ((name, value) in files) {
            assertEquals(name, value.jsonPrimitive.content, Fingerprint.of(PhoneFixtures.file(name)))
        }
    }

    @Test fun `generated files of every length and tag layout match too`() {
        for (case in expected.getValue("generated").jsonArray.map { it.jsonObject }) {
            val name = case.getValue("name").jsonPrimitive.content
            val file = folder.newFile()
            file.writeBytes(generated(case))
            assertEquals(name, case.getValue("fingerprint").jsonPrimitive.content, Fingerprint.of(file, name))
        }
    }

    /** The same formula as `generated` in `phone_fingerprints.rs`. */
    private fun generated(case: JsonObject): ByteArray {
        fun number(key: String) = case[key]?.jsonPrimitive?.int ?: 0
        val out = ByteArrayOutputStream()
        val id3v2 = number("id3v2")
        if (id3v2 > 0) {
            out.write("ID3\u0003\u0000\u0000".toByteArray())
            for (i in 3 downTo 0) out.write((id3v2 shr (7 * i)) and 0x7f)
            out.write(ByteArray(id3v2) { 'x'.code.toByte() })
        }
        out.write(ByteArray(number("len")) { ((it * 31) ushr 3).toByte() })
        if (case["id3v1"]?.jsonPrimitive?.boolean == true) {
            out.write("TAG".toByteArray())
            out.write(ByteArray(125))
        }
        val ape = number("ape")
        if (ape > 0) {
            out.write(ByteArray(ape) { 'i'.code.toByte() })
            out.write("APETAGEX".toByteArray())
            val words = ByteBuffer.allocate(16).order(ByteOrder.LITTLE_ENDIAN)
            words
                .putInt(2000)
                .putInt(ape + 32)
                .putInt(1)
                .putInt(0)
            out.write(words.array())
            out.write(ByteArray(8))
        }
        return out.toByteArray()
    }
}
