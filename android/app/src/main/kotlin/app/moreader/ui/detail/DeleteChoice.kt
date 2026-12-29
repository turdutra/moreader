package app.moreader.ui.detail

import app.moreader.data.model.WorkItem

/** One thing the "Delete…" dialog can delete (ADR 0030). */
data class DeleteChoice(
    val itemIds: List<Long>,
    /** Nothing of the book is left afterwards. */
    val wholeBook: Boolean,
)

/**
 * What can be deleted of a book with [items]: the whole book when every item is deletable (the only choice when it has
 * one), then each deletable format when there are several. Empty: no "Delete…".
 */
fun deleteChoices(items: List<WorkItem>): List<DeleteChoice> {
    val deletable = items.filter { it.deletable }
    if (deletable.isEmpty()) return emptyList()
    val whole = DeleteChoice(items.map { it.id }, wholeBook = true)
    if (items.size == 1) return listOf(whole)
    val single = deletable.map { DeleteChoice(listOf(it.id), wholeBook = false) }
    return if (deletable.size == items.size) listOf(whole) + single else single
}
