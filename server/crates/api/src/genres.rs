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
    /// `GET /api/v1/facets` only: name the tags that contain this (case, accents and punctuation
    /// ignored), not only the most used.
    tag_q: Option<String>,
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

/// A tag and how many books have it.
#[derive(Debug, Serialize, ToSchema)]
pub struct TagCount {
    /// As the `tag` filter takes it (ASCII case ignored).
    pub tag: String,
    pub count: i64,
}

/// One of your folders and how many of the matching books are in it.
#[derive(Debug, Serialize, ToSchema)]
pub struct ShelfCount {
    pub id: i64,
    /// As stored. With `parent_id`, clients can show the path of a folder inside another.
    pub name: String,
    pub parent_id: Option<i64>,
    pub count: i64,
}

/// What can be chosen in the Library's filter, with counts.
#[derive(Debug, Serialize, ToSchema)]
pub struct Facets {
    pub genres: Vec<GenreCount>,
    pub formats: Vec<FormatCount>,
    pub languages: Vec<LanguageCount>,
    /// At most 50, most books first. Always sent; optional here because older servers do not have
    /// it.
    #[schema(required = false)]
    pub tags: Vec<TagCount>,
    /// Your own normal folders, by name, also those with a count of 0. Always sent, as `tags`.
    #[schema(required = false)]
    pub shelves: Vec<ShelfCount>,
}

async fn filter_of(
    state: &AppState,
    user: &AuthUser,
    query: FacetQuery,
) -> Result<WorkFilter, ApiError> {
    if [&query.q, &query.tag_q].iter().any(|q| {
        q.as_deref()
            .is_some_and(|q| q.chars().count() > MAX_QUERY_CHARS)
    }) {
        return Err(ApiError::bad_request(
            "invalid_request",
            format!("q and tag_q can have at most {MAX_QUERY_CHARS} characters."),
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

/// The genres, formats, languages and tags of the books you can see, and your folders, with counts.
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
    ApiQuery(mut query): ApiQuery<FacetQuery>,
) -> Result<Json<Facets>, ApiError> {
    let tag_q = query.tag_q.take();
    let filter = filter_of(&state, &user, query).await?;
    let found = works::facets(&state.db, &user.access, &filter, tag_q.as_deref()).await?;
    Ok(Json(Facets {
        tags: found
            .tags
            .into_iter()
            .map(|(tag, count)| TagCount { tag, count })
            .collect(),
        shelves: found
            .shelves
            .into_iter()
            .map(|s| ShelfCount {
                id: s.id,
                name: s.name,
                parent_id: s.parent_id,
                count: s.count,
            })
            .collect(),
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
