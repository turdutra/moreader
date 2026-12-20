package app.moreader.support

import app.moreader.data.model.ContinueItem
import app.moreader.data.model.Contributor
import app.moreader.data.model.ContributorRole
import app.moreader.data.model.ItemKind
import app.moreader.data.model.ReadStatus
import app.moreader.data.model.SeriesRef
import app.moreader.data.model.WorkDetail
import app.moreader.data.model.WorkItem
import app.moreader.data.model.WorkSummary

fun summary(
    id: Long,
    title: String,
    author: String = "Some Author",
    kinds: List<ItemKind> = listOf(ItemKind.Epub),
    series: SeriesRef? = null,
    rating: Int? = null,
    status: ReadStatus? = null,
    contributors: List<Contributor> = listOf(Contributor(id, author, ContributorRole.Author)),
) = WorkSummary(id, title, null, contributors, null, kinds, false, rating, status, series)

fun detail(
    summary: WorkSummary,
    description: String? = "A long story.",
    items: List<WorkItem> = emptyList(),
) = WorkDetail(summary, null, description, "9780000000001", null, "en", 1999, items, hasDetail = true)

fun continueItem(
    workId: Long,
    title: String,
    percent: Double,
) = ContinueItem(workId * 10, workId, ItemKind.Epub, title, null, emptyList(), null, percent, null, null, 1L)
