package app.moreader.similar

import app.moreader.support.Json

/** Answers of the similar books routes. */
object SimilarJson {
    fun work(
        id: Long,
        title: String,
        because: String? = null,
    ) = """{"work":${Json.work(id, title, cover = true)},"external":null,"because":${because(because)}}"""

    fun external(
        id: Long,
        title: String,
        url: String = "https://hardcover.app/books/x",
        because: String? = null,
    ) = """{"work":null,"external":{"id":$id,"title":"$title","authors":["A. Writer"],"published_year":1999,""" +
        """"description":"About $title.","cover_url":"/api/v1/works/1/similar/$id/cover","url":"$url"},"because":${because(because)}}"""

    fun answer(
        vararg items: String,
        status: String = "ready",
    ) = """{"status":"$status","source":"hardcover","items":[${items.joinToString(",")}]}"""

    private fun because(title: String?) = if (title == null) "[]" else """[{"work_id":9,"title":"$title"}]"""
}
