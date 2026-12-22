package app.moreader.library

import app.moreader.data.library.authorSort
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Test
import java.io.File

/** The server's rule (`domain::author`), tested with the same table. */
class AuthorSortTest {
    @Test fun `every example is filed as the server files it`() {
        val cases = Json
            .parseToJsonElement(
                listOf("../../fixtures", "../fixtures")
                    .map {
                        File(it, "author_sort.json")
                    }.first { it.isFile }
                    .readText(),
            ).jsonArray
        for (case in cases.map { it.jsonObject }) {
            val name = case.getValue("name").jsonPrimitive.content
            assertEquals(name, case.getValue("sort").jsonPrimitive.content, authorSort(name))
        }
    }
}
