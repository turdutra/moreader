//! Genres and the facets of the Library's filter (ADR 0026): `GET /api/v1/genres` and
//! `GET /api/v1/facets`. Both count only what the works list would show you.

use axum::Json;
use axum::extract::State;
use db::works::{self, WorkFilter};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::error::{ApiError, ApiQuery, ErrorBody};
use crate::session::AuthUser;
use crate::state::AppState;
use crate::works::{ItemKind, parse_expr};

const MAX_QUERY_CHARS: usize = 200;

/// The parameters of the works list that narrow what is counted.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct FacetQuery {
    /// As on `GET /api/v1/works`.
    q: Option<String>,
    /// As on `GET /api/v1/works`.
    library_id: Option<i64>,
    /// As on `GET /api/v1/works`.
    kind: Option<ItemKind>,
    /// As on `GET /api/v1/works` (JSON text). To count the choices of one group (say genres),
    /// leave that group's own condition out.
    filter: Option<String>,
    /// As on `GET /api/v1/works`. Default false.
    include_hidden: Option<bool>,
}

/// A genre and how many books have it.
#[derive(Debug, Serialize, ToSchema)]
pub struct GenreCount {
    /// The slug (`fantasy`); its name is `genre.<slug>` in the message catalog.
    pub slug: String,
    pub count: i64,
}

/// The genres in use.
#[derive(Debug, Serialize, ToSchema)]
pub struct GenreList {
    /// Most books first. Genres no book has are not listed.
    pub items: Vec<GenreCount>,
}

/// A format and how many books have it.
#[derive(Debug, Serialize, ToSchema)]
pub struct FormatCount {
    pub kind: ItemKind,
    pub count: i64,
}

/// A language and how many books have it.
#[derive(Debug, Serialize, ToSchema)]
pub struct LanguageCount {
    /// The primary code (`en` also counts `en-GB`), as the `language` filter takes it.
    pub code: String,
    pub count: i64,
}

/// What can be chosen in the Library's filter, with counts.
#[derive(Debug, Serialize, ToSchema)]
pub struct Facets {
    pub genres: Vec<GenreCount>,
    pub formats: Vec<FormatCount>,
    pub languages: Vec<LanguageCount>,
}

async fn filter_of(
    state: &AppState,
    user: &AuthUser,
    query: FacetQuery,
) -> Result<WorkFilter, ApiError> {
    if query
        .q
        .as_deref()
        .is_some_and(|q| q.chars().count() > MAX_QUERY_CHARS)
    {
        return Err(ApiError::bad_request(
            "invalid_request",
            format!("q can have at most {MAX_QUERY_CHARS} characters."),
        ));
    }
    Ok(WorkFilter {
        q: query.q,
        library_id: query.library_id,
        kind: query.kind.map(Into::into),
        expr: parse_expr(state, &user.access, query.filter.as_deref()).await?,
        include_hidden: query.include_hidden.unwrap_or(false),
        ..WorkFilter::default()
    })
}

fn genre_counts(list: Vec<(String, i64)>) -> Vec<GenreCount> {
    list.into_iter()
        .map(|(slug, count)| GenreCount { slug, count })
        .collect()
}

/// The genres of the books you can see, with counts.
#[utoipa::path(
    get, path = "/api/v1/genres", operation_id = "list_genres", tag = "works",
    security(("bearer" = []), ("cookie" = [])),
    params(FacetQuery),
    responses(
        (status = 200, body = GenreList),
        (status = 400, description = "Bad query parameter (`invalid_request`) or filter (`invalid_filter`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
    )
)]
pub(crate) async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    ApiQuery(query): ApiQuery<FacetQuery>,
) -> Result<Json<GenreList>, ApiError> {
    let filter = filter_of(&state, &user, query).await?;
    let items = works::genre_counts(&state.db, &user.access, &filter).await?;
    Ok(Json(GenreList {
        items: genre_counts(items),
    }))
}

/// The genres, formats and languages of the books you can see, with counts.
#[utoipa::path(
    get, path = "/api/v1/facets", operation_id = "get_facets", tag = "works",
    security(("bearer" = []), ("cookie" = [])),
    params(FacetQuery),
    responses(
        (status = 200, body = Facets),
        (status = 400, description = "Bad query parameter (`invalid_request`) or filter (`invalid_filter`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
    )
)]
pub(crate) async fn facets(
    State(state): State<AppState>,
    user: AuthUser,
    ApiQuery(query): ApiQuery<FacetQuery>,
) -> Result<Json<Facets>, ApiError> {
    let filter = filter_of(&state, &user, query).await?;
    let found = works::facets(&state.db, &user.access, &filter).await?;
    Ok(Json(Facets {
        genres: genre_counts(found.genres),
        formats: found
            .formats
            .into_iter()
            .map(|(kind, count)| FormatCount {
                kind: kind.into(),
                count,
            })
            .collect(),
        languages: found
            .languages
            .into_iter()
            .map(|(code, count)| LanguageCount { code, count })
            .collect(),
    }))
}
