package app.moreader.feature.reader

import app.moreader.feature.reader.locator.BookPosition
import kotlinx.serialization.json.Json
import java.io.File

/** Test resources and the repository files the drift tests compare against. */
object TestFiles {
    /** The module directory: Gradle runs unit tests from there. */
    val module: File = File(".").absoluteFile.normalize()

    /** The repository root (`android/feature/reader` is three levels down). */
    val repo: File = module.parentFile!!.parentFile!!.parentFile!!

    fun resource(name: String): File {
        val url = checkNotNull(TestFiles::class.java.classLoader!!.getResource(name)) { "missing test resource $name" }
        return File(url.toURI())
    }

    fun text(name: String): String = resource(name).readText()

    fun locator(name: String): BookPosition =
        checkNotNull(BookPosition.fromJson(Json.parseToJsonElement(text("locators/$name.json")))) { "$name is not a locator" }
}
