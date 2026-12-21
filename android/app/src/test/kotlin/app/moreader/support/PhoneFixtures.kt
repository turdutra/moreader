package app.moreader.support

import app.moreader.data.phone.ImportSource
import java.io.File

/** The files of `fixtures/phone/` (made by its `make.py`), which the server's scanner is tested against too. */
object PhoneFixtures {
    val dir: File get() = listOf("../../fixtures/phone", "../fixtures/phone").map(::File).first { it.isDirectory }

    fun file(name: String) = File(dir, name)

    fun source(
        name: String,
        called: String = name,
        folder: String? = null,
        mimeType: String? = null,
    ) = ImportSource(called, file(name).length(), mimeType, folder) { file(name).inputStream() }
}
