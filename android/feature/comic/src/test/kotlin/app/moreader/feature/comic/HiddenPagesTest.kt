package app.moreader.feature.comic

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import java.io.File

/** Hidden pages (ADR 0039 slice 13): the table of fixtures/comic-hidden.json, as the web reader. */
@RunWith(RobolectricTestRunner::class)
class HiddenPagesTest {
    private val cases =
        JSONObject(listOf("../../../fixtures", "../fixtures").map { File(it, "comic-hidden.json") }.first { it.isFile }.readText())
            .getJSONArray("cases")

    private fun JSONArray.ints() = List(length()) { getInt(it) }

    private fun JSONArray.pairs() = List(length()) { getJSONArray(it).getInt(0) to getJSONArray(it).getInt(1) }

    @Test
    fun `what is skipped is what the web skips`() {
        for (i in 0 until cases.length()) {
            val case = cases.getJSONObject(i)
            val name = case.getString("name")
            val out = case.getJSONArray("hidden").ints().toSet()
            val hidden = List(case.getInt("count")) { it in out }
            val order = readingOrder(hidden, case.getBoolean("show"), case.optInt("peek", -1))
            assertEquals(name, case.getJSONArray("order").ints(), order)
            val double = case.getJSONArray("double")
            assertEquals(
                name,
                List(double.length()) { double.getJSONArray(it).ints() },
                buildSpreads(order.size, double = true).map { spread -> spread.map { order[it] } },
            )
            for ((from, to) in case.getJSONArray("open").pairs()) assertEquals(name, to, nextInOrder(order, from))
            for ((from, to) in case.getJSONArray("store").pairs()) assertEquals(name, to, storedPage(hidden, from).page)
            for ((page, percent) in case.getJSONArray("percent").pairs()) {
                assertEquals(name, percent.toDouble(), storedPage(hidden, page).fraction * 100, 0.05)
            }
            val unhidden = unhiddenPages(hidden)
            for ((page, left) in case.getJSONArray("left").pairs()) {
                assertEquals(name, left, unhidden.size - ordinalIn(unhidden, page))
            }
        }
    }
}
