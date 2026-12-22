package app.moreader.ui.similar

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import app.moreader.AccountServices
import app.moreader.data.phone.PhoneIds
import app.moreader.data.repo.SimilarBook
import app.moreader.data.repo.SimilarRepository
import app.moreader.ui.common.LocalOffline

/**
 * The books like [workId], or "For you" when it is null, loaded while the screen that asks is open. Until there
 * is an answer, what this run of the app showed last; a book from the phone or no account has none.
 */
@Composable
fun rememberSimilar(
    account: AccountServices?,
    workId: Long? = null,
    /** Of a whole series, instead of a book. */
    seriesId: Long? = null,
): List<SimilarBook> {
    if (account == null || (workId != null && PhoneIds.isPhone(workId))) return emptyList()
    val repository =
        remember(account) {
            SimilarRepository(
                account.api,
                account.db.journal(),
                account.mappers,
                account.session.serverId,
                account.session.user.id,
            )
        }
    // New state per account and book: a late answer has nowhere to show on another one.
    val key = if (seriesId != null) "series-$seriesId" else "${workId ?: 0}"
    var books by remember(repository, key) { mutableStateOf(account.similarShown[key].orEmpty()) }
    // Asked again when the server can be reached again.
    LaunchedEffect(repository, key, LocalOffline.current) {
        (if (seriesId != null) repository.ofSeries(seriesId) else repository.books(workId)).collect {
            books = it
            account.similarShown[key] = it
        }
    }
    return books
}
