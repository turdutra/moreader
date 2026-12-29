//! The books and series of the Library in one list (ADR 0034): `GET /api/v1/library` and
//! `GET /api/v1/library/ids`. Parameters, limits, errors and access rules are those of
//! `GET /api/v1/works`.

use axum::Json;
use axum::extract::State;
use db::library::{self, Entry};
use db::works::{Sort, SortKey, WorkFilter};
use serde::Serialize;
use utoipa::ToSchema;

use crate::error::{ApiError, ApiQuery, ErrorBody};
use crate::series::SeriesSummary;
use crate::session::AuthUser;
use crate::state::AppState;
use crate::works::{
    IdList, ListWorksQuery, WorkIdsQuery, WorkSummary, page_filter, summaries, work_filter,
};

/// One card of the Library: exactly one of `work` and `series` is there.
#[derive(Debug, Serialize, ToSchema)]
pub struct LibraryEntry {
    /// A book: without a series, or the only one of its series that matches.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub work: Option<WorkSummary>,
    /// A series of which two or more books match; they are not listed on their own.
    /// `matching_count` counts those.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub series: Option<SeriesSummary>,
}

/// Puts `filter` in the order of its shelf, if `sort=shelf` asked for it.
fn shelf_sort(filter: &mut WorkFilter, reverse: Option<bool>) -> Result<(), ApiError> {
    let Some(reverse) = reverse else {
        return Ok(());
    };
    if filter.expr.as_ref().and_then(|f| f.top_shelf()).is_none() {
        return Err(ApiError::bad_request(
            "invalid_sort",
            "sort=shelf needs a filter with exactly one shelf: {\"in_collection\": id}, on its own \
             or in the outermost \"all\".",
        ));
    }
    filter.sort = Some(Sort {
        key: SortKey::Collection,
        reverse,
    });
    Ok(())
}

/// One page of the books and series.
#[derive(Debug, Serialize, ToSchema)]
pub struct LibraryPage {
    /// How many entries there are in all, not only on this page.
    pub total: i64,
    /// How many books match in all, those inside series entries included.
    pub work_total: i64,
    pub limit: i64,
    pub offset: i64,
    pub items: Vec<LibraryEntry>,
}

/// The books and series, ordered by title.
///
/// As `GET /api/v1/works`, but two or more matching books of one series are one series entry, and
/// each word of `q` may also be in the name of the series. A series sorts among the books by its
/// name (`title`), the author of its first matching book (`author`), its newest matching book
/// (`added`, `published`), your best rating (`rating`) or your latest read (`last_read`);
/// `series` lists the series by name, then the other books by title.
///
/// `shelf` needs exactly one folder in the filter (`in_collection`, on its own or in the outermost
/// `all`) and lists its books in the folder's order, every one as a book, without series entries.
#[utoipa::path(
    get, path = "/api/v1/library", operation_id = "list_library", tag = "works",
    security(("bearer" = []), ("cookie" = [])),
    params(ListWorksQuery),
    responses(
        (status = 200, body = LibraryPage),
        (status = 400, description = "Bad query parameter (`invalid_request`, `invalid_sort`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
    )
)]
pub(crate) async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    ApiQuery(mut query): ApiQuery<ListWorksQuery>,
) -> Result<Json<LibraryPage>, ApiError> {
    let shelf = query.take_shelf_sort();
    let (mut filter, limit, offset) = page_filter(&state, &user, query).await?;
    shelf_sort(&mut filter, shelf)?;
    let page = library::search(&state.db, &user.access, &filter, limit, offset).await?;

    // The books of the page get the viewer's marks together.
    let mut books = Vec::new();
    let order: Vec<Option<SeriesSummary>> = page
        .entries
        .into_iter()
        .map(|entry| match entry {
            Entry::Work(work) => {
                books.push(*work);
                None
            }
            Entry::Series(series) => Some(series.into()),
        })
        .collect();
    let mut books = summaries(&state, &user, books).await?.into_iter();
    let items = order
        .into_iter()
        .map(|series| LibraryEntry {
            work: if series.is_none() { books.next() } else { None },
            series,
        })
        .collect();
    Ok(Json(LibraryPage {
        total: page.total,
        work_total: page.work_total,
        limit,
        offset,
        items,
    }))
}

/// The ids of all the books that match, in the order of the entries, the books of a series
/// together in reading order (at most 10,000).
#[utoipa::path(
    get, path = "/api/v1/library/ids", operation_id = "list_library_ids", tag = "works",
    security(("bearer" = []), ("cookie" = [])),
    params(WorkIdsQuery),
    responses(
        (status = 200, body = IdList),
        (status = 400, description = "Bad query parameter (`invalid_request`, `invalid_sort`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
    )
)]
pub(crate) async fn ids(
    State(state): State<AppState>,
    user: AuthUser,
    ApiQuery(mut query): ApiQuery<WorkIdsQuery>,
) -> Result<Json<IdList>, ApiError> {
    let shelf = query.take_shelf_sort();
    let mut filter = work_filter(&state, &user, query).await?;
    shelf_sort(&mut filter, shelf)?;
    Ok(Json(
        library::ids(&state.db, &user.access, &filter).await?.into(),
    ))
}
