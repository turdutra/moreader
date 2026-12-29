//! Folders (ADR 0014): `/api/v1/collections`. A tree of virtual folders per user that holds works
//! (optionally in a fixed reading order) or, for a *smart folder*, a saved filter. Folders never
//! touch the library's files. Other users can follow a `shared` folder read-only: they see only
//! the works *they* may access, and every change (`PATCH`, `DELETE`, adding, moving) is the
//! owner's alone (403 `read_only` for anyone else who can see it, 404 for anyone who cannot).

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use db::collections::{
    self, Collection, CollectionPatch, CollectionRow, NewCollection, UnderParent, Whose,
    WorksOutcome,
};
use db::filter::{self, Filter};
use db::works::WorkMatch;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::{IntoParams, ToSchema};

use crate::error::{ApiError, ApiJson, ApiPath, ApiQuery, ErrorBody};
use crate::reviews::double_option;
use crate::session::AuthUser;
use crate::state::{AppState, unix_now};
use crate::works::{ItemKind, WorkPage, invalid_filter, parse_sort, summaries};

const DEFAULT_LIMIT: i64 = 50;
const MAX_LIMIT: i64 = 200;

/// What a folder holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum CollectionKind {
    /// Holds the works that were put in it.
    Folder,
    /// Holds nothing: its contents are its saved filter, evaluated for whoever opens it.
    Smart,
}

/// Who can see a folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Visibility {
    Private,
    /// Every user of the server can read it (never change it).
    Shared,
}

/// A folder.
#[derive(Debug, Serialize, ToSchema)]
pub struct CollectionInfo {
    pub id: i64,
    /// The folder it is in; null at the top. Always null for a folder that is not yours.
    pub parent_id: Option<i64>,
    pub name: String,
    pub description: Option<String>,
    pub kind: CollectionKind,
    /// A reading list: its works keep the order they were put in (`PUT .../order`).
    pub ordered: bool,
    /// A smart folder's filter (see `POST /api/v1/filters/validate`); null for a normal folder.
    #[schema(value_type = Option<Object>)]
    pub filter: Option<Value>,
    pub visibility: Visibility,
    /// The work whose cover stands for the folder, if one was chosen (and you can see it).
    pub cover_work_id: Option<i64>,
    pub cover_url: Option<String>,
    /// Its place among the folders next to it.
    pub position: i64,
    /// How many works of a normal folder you can see in it; null for a smart folder (open it).
    /// In a list with counts (see `GET /api/v1/collections`) it is set for smart folders too,
    /// and follows `include_hidden` like the works list.
    pub work_count: Option<i64>,
    /// Only in a list with counts: how many of those works match `kind`, `filter` and
    /// `library_id`.
    #[schema(required = false)]
    pub matching_count: Option<i64>,
    /// Only in a list with counts: how many of the works you finished.
    #[schema(required = false)]
    pub finished_count: Option<i64>,
    /// Who made it.
    pub owner: String,
    /// It is yours (you can change it).
    pub mine: bool,
    /// Unix seconds.
    pub created_at: i64,
    /// Unix seconds.
    pub updated_at: i64,
}

impl CollectionInfo {
    fn new(row: CollectionRow, viewer: &AuthUser, cover_visible: bool) -> Self {
        let c = row.collection;
        let mine = c.user_id == viewer.id;
        let cover_work_id = c.cover_work_id.filter(|_| cover_visible);
        Self {
            id: c.id,
            parent_id: c.parent_id.filter(|_| mine),
            name: c.name,
            description: c.description,
            kind: if c.kind == "smart" {
                CollectionKind::Smart
            } else {
                CollectionKind::Folder
            },
            ordered: c.ordered,
            filter: c
                .filter_json
                .as_deref()
                .and_then(|f| serde_json::from_str(f).ok()),
            visibility: if c.visibility == "shared" {
                Visibility::Shared
            } else {
                Visibility::Private
            },
            cover_work_id,
            cover_url: cover_work_id.map(|id| format!("/api/v1/works/{id}/cover")),
            position: c.position,
            work_count: row.work_count,
            matching_count: row.matching_count,
            finished_count: row.finished_count,
            owner: row.owner,
            mine,
            created_at: c.created_at,
            updated_at: c.updated_at,
        }
    }
}

async fn infos(
    state: &AppState,
    user: &AuthUser,
    rows: Vec<CollectionRow>,
) -> Result<Vec<CollectionInfo>, ApiError> {
    let covers: Vec<i64> = rows
        .iter()
        .filter_map(|r| r.collection.cover_work_id)
        .collect();
    let visible: std::collections::HashSet<i64> = user
        .access
        .visible_work_ids(&state.db, &covers)
        .await?
        .into_iter()
        .collect();
    Ok(rows
        .into_iter()
        .map(|r| {
            let ok = r
                .collection
                .cover_work_id
                .is_none_or(|id| visible.contains(&id));
            CollectionInfo::new(r, user, ok)
        })
        .collect())
}

async fn one_info(state: &AppState, user: &AuthUser, id: i64) -> Result<CollectionInfo, ApiError> {
    let row = collections::get_row(&state.db, &user.access, id)
        .await?
        .ok_or_else(not_found)?;
    Ok(infos(state, user, vec![row]).await?.remove(0))
}

fn not_found() -> ApiError {
    ApiError::not_found("No such folder.")
}

/// A folder the user may read; and, when `own` is set, owns.
async fn folder(
    state: &AppState,
    user: &AuthUser,
    id: i64,
    own: bool,
) -> Result<Collection, ApiError> {
    let found = collections::get_readable(&state.db, user.id, id)
        .await?
        .ok_or_else(not_found)?;
    if own && found.user_id != user.id {
        return Err(ApiError::forbidden(
            "read_only",
            "This folder is shared with you read-only. Only its owner can change it.",
        ));
    }
    Ok(found)
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListCollectionsQuery {
    /// Only the folders inside this folder; `0` for the top level. Without it, every level (a
    /// flat list you can turn into a tree with `parent_id`).
    parent_id: Option<i64>,
    /// `true`: only the folders other users shared with you. `false`: only yours. Without it:
    /// yours, then the shared ones.
    shared: Option<bool>,
    /// Fill in `work_count`, `matching_count` and `finished_count` of every folder, smart ones
    /// included. Implied by `kind`, `filter` and `library_id`.
    counts: Option<bool>,
    /// As on `GET /api/v1/works`, for `matching_count`. Every folder stays listed (0 = none).
    kind: Option<ItemKind>,
    /// As on `GET /api/v1/works` (JSON text), for `matching_count`.
    filter: Option<String>,
    /// As on `GET /api/v1/works`, for `matching_count`.
    library_id: Option<i64>,
    /// With counts: count the works you hid too (default false, as the works list; note that
    /// opening a normal folder shows its hidden works).
    include_hidden: Option<bool>,
}

/// Your folders and the ones other users shared. Yours come first (tree order: by parent, then
/// position, then name), then the others by owner.
#[utoipa::path(
    get, path = "/api/v1/collections", operation_id = "list_collections", tag = "collections",
    security(("bearer" = []), ("cookie" = [])),
    params(ListCollectionsQuery),
    responses(
        (status = 200, body = Vec<CollectionInfo>),
        (status = 400, description = "Bad query parameter (`invalid_request`) or filter (`invalid_filter`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
    )
)]
pub(crate) async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    ApiQuery(query): ApiQuery<ListCollectionsQuery>,
) -> Result<Json<Vec<CollectionInfo>>, ApiError> {
    let whose = match query.shared {
        None => Whose::MineAndShared,
        Some(true) => Whose::SharedByOthers,
        Some(false) => Whose::Mine,
    };
    let under = match query.parent_id {
        None => UnderParent::Any,
        Some(0) => UnderParent::Roots,
        Some(id) if id > 0 => UnderParent::Of(id),
        Some(_) => {
            return Err(ApiError::bad_request(
                "invalid_request",
                "parent_id must be 0 (the top level) or a folder id.",
            ));
        }
    };
    let wanted = query.counts.unwrap_or(false)
        || query.kind.is_some()
        || query.filter.is_some()
        || query.library_id.is_some();
    let chips = WorkMatch {
        library_id: query.library_id,
        kind: query.kind.map(Into::into),
        expr: crate::works::parse_expr(&state, &user.access, query.filter.as_deref()).await?,
    };
    let mut rows = collections::list(&state.db, &user.access, whose, under).await?;
    if wanted {
        let include_hidden = query.include_hidden.unwrap_or(false);
        collections::count_matches(&state.db, &user.access, &mut rows, &chips, include_hidden)
            .await?;
    }
    Ok(Json(infos(&state, &user, rows).await?))
}

/// What `POST /api/v1/collections` takes.
#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateCollectionRequest {
    /// 1 to 200 characters.
    pub name: String,
    /// The folder to put it in (one of yours, not a smart folder); absent or null for the top.
    /// Folders nest at most 8 levels deep.
    pub parent_id: Option<i64>,
    /// `folder` (default) or `smart`.
    pub kind: Option<CollectionKind>,
    /// Make it a reading list. Not for a smart folder.
    pub ordered: Option<bool>,
    /// A smart folder's filter (required for `smart`, refused for `folder`).
    #[schema(value_type = Option<Object>)]
    pub filter: Option<Value>,
    /// `private` (default) or `shared`.
    pub visibility: Option<Visibility>,
    /// Up to 5000 characters.
    pub description: Option<String>,
}

/// Check a smart folder's filter and give the JSON to store.
async fn checked_filter(
    state: &AppState,
    user: &AuthUser,
    value: &Value,
) -> Result<String, ApiError> {
    let parsed = Filter::from_value(value).map_err(invalid_filter)?;
    filter::check_references(&state.db, &user.access, &parsed)
        .await?
        .map_err(invalid_filter)?;
    Ok(value.to_string())
}

/// Make a folder.
#[utoipa::path(
    post, path = "/api/v1/collections", operation_id = "create_collection", tag = "collections",
    security(("bearer" = []), ("cookie" = [])),
    request_body = CreateCollectionRequest,
    responses(
        (status = 201, body = CollectionInfo),
        (status = 400, description = "Bad name, parent, depth or filter (`invalid_request`, `invalid_filter`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "CSRF header missing (`csrf`)", body = ErrorBody),
    )
)]
pub(crate) async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    ApiJson(req): ApiJson<CreateCollectionRequest>,
) -> Result<(StatusCode, Json<CollectionInfo>), ApiError> {
    let smart = req.kind == Some(CollectionKind::Smart);
    let filter_json = match (&req.filter, smart) {
        (Some(f), true) => Some(checked_filter(&state, &user, f).await?),
        (None, true) => {
            return Err(ApiError::bad_request(
                "invalid_request",
                "A smart folder needs a filter.",
            ));
        }
        (Some(_), false) => {
            return Err(ApiError::bad_request(
                "invalid_request",
                "Only a smart folder has a filter (set kind to \"smart\").",
            ));
        }
        (None, false) => None,
    };
    let new = NewCollection {
        name: req.name,
        description: req.description,
        parent_id: req.parent_id,
        smart,
        ordered: req.ordered.unwrap_or(false),
        filter_json,
        shared: req.visibility == Some(Visibility::Shared),
    };
    let made = collections::create(&state.db, user.id, &new, unix_now()).await?;
    Ok((
        StatusCode::CREATED,
        Json(one_info(&state, &user, made.id).await?),
    ))
}

/// One folder you can read.
#[utoipa::path(
    get, path = "/api/v1/collections/{id}", operation_id = "get_collection", tag = "collections",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Folder id")),
    responses(
        (status = 200, body = CollectionInfo),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "No such folder (or it is someone else's and not shared)", body = ErrorBody),
    )
)]
pub(crate) async fn get(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<i64>,
) -> Result<Json<CollectionInfo>, ApiError> {
    Ok(Json(one_info(&state, &user, id).await?))
}

/// What `PATCH /api/v1/collections/{id}` takes. A field that is absent stays; `null` clears the
/// ones that can be empty.
#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateCollectionRequest {
    pub name: Option<String>,
    #[serde(default, deserialize_with = "double_option")]
    #[schema(value_type = Option<String>)]
    pub description: Option<Option<String>>,
    /// Turn the reading order on or off (positions are kept).
    pub ordered: Option<bool>,
    /// Replace a smart folder's filter.
    #[schema(value_type = Option<Object>)]
    pub filter: Option<Value>,
    pub visibility: Option<Visibility>,
    /// The cover: a work you can see; `null` removes it.
    #[serde(default, deserialize_with = "double_option")]
    #[schema(value_type = Option<i64>)]
    pub cover_work_id: Option<Option<i64>>,
    /// Its place among the folders next to it.
    pub position: Option<i64>,
}

/// Change one of your folders (not its place in the tree: see `POST .../move`).
#[utoipa::path(
    patch, path = "/api/v1/collections/{id}", operation_id = "update_collection", tag = "collections",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Folder id")),
    request_body = UpdateCollectionRequest,
    responses(
        (status = 200, body = CollectionInfo),
        (status = 400, description = "Bad value (`invalid_request`, `invalid_filter`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "It is shared with you read-only (`read_only`) or CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such folder", body = ErrorBody),
    )
)]
pub(crate) async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<i64>,
    ApiJson(req): ApiJson<UpdateCollectionRequest>,
) -> Result<Json<CollectionInfo>, ApiError> {
    folder(&state, &user, id, true).await?;
    if let Some(Some(cover)) = req.cover_work_id {
        crate::access::require_work(&state, &user.access, cover).await?;
    }
    let filter_json = match &req.filter {
        Some(f) => Some(checked_filter(&state, &user, f).await?),
        None => None,
    };
    let patch = CollectionPatch {
        name: req.name,
        description: req.description,
        ordered: req.ordered,
        filter_json,
        shared: req.visibility.map(|v| v == Visibility::Shared),
        cover_work_id: req.cover_work_id,
        position: req.position,
    };
    collections::update(&state.db, &user.access, id, &patch, unix_now())
        .await?
        .ok_or_else(not_found)?;
    Ok(Json(one_info(&state, &user, id).await?))
}

/// Delete one of your folders and everything inside it. The works stay in the library.
#[utoipa::path(
    delete, path = "/api/v1/collections/{id}", operation_id = "delete_collection", tag = "collections",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Folder id")),
    responses(
        (status = 204, description = "Deleted"),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "It is shared with you read-only (`read_only`) or CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such folder", body = ErrorBody),
    )
)]
pub(crate) async fn delete(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<i64>,
) -> Result<StatusCode, ApiError> {
    folder(&state, &user, id, true).await?;
    if collections::delete(&state.db, user.id, id, unix_now()).await? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(not_found())
    }
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CollectionWorksQuery {
    /// Page size, 1 to 200 (default 50).
    limit: Option<i64>,
    /// How many works to skip (default 0).
    offset: Option<i64>,
    /// `title`, `added`, `series`, `rating`, `last_read`, with `-` to reverse (see
    /// `GET /api/v1/works`). A reading list is in its own order unless you give one.
    sort: Option<String>,
    /// Smart folders only: also list the works you hid. (A normal folder always lists them,
    /// marked `hidden`.)
    include_hidden: Option<bool>,
}

/// The works in a folder you can read: only the ones you may access. A smart folder is evaluated
/// now, for you.
#[utoipa::path(
    get, path = "/api/v1/collections/{id}/works", operation_id = "list_collection_works", tag = "collections",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Folder id"), CollectionWorksQuery),
    responses(
        (status = 200, body = WorkPage),
        (status = 400, description = "Bad query parameter (`invalid_request`, `invalid_sort`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "No such folder", body = ErrorBody),
    )
)]
pub(crate) async fn works(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<i64>,
    ApiQuery(query): ApiQuery<CollectionWorksQuery>,
) -> Result<Json<WorkPage>, ApiError> {
    let limit = query.limit.unwrap_or(DEFAULT_LIMIT);
    let offset = query.offset.unwrap_or(0);
    if limit < 1 || offset < 0 {
        return Err(ApiError::bad_request(
            "invalid_request",
            "limit must be at least 1 and offset at least 0.",
        ));
    }
    let limit = limit.min(MAX_LIMIT);
    let sort = parse_sort(query.sort.as_deref())?;
    let found = folder(&state, &user, id, false).await?;
    let page = collections::works(
        &state.db,
        &user.access,
        &found,
        sort,
        query.include_hidden.unwrap_or(false),
        limit,
        offset,
    )
    .await?;
    let items = summaries(&state, &user, page.works).await?;
    Ok(Json(WorkPage {
        total: page.total,
        limit,
        offset,
        items,
    }))
}

/// A list of work ids (`POST .../works` and `PUT .../order`).
#[derive(Debug, Deserialize, ToSchema)]
pub struct WorkIds {
    /// At most 500.
    pub work_ids: Vec<i64>,
}

/// The answer of `POST /api/v1/collections/{id}/works`.
#[derive(Debug, Serialize, ToSchema)]
pub struct AddedWorks {
    /// How many were newly added (works that were already in it do not count).
    pub added: u64,
}

fn works_outcome(outcome: WorksOutcome) -> Result<u64, ApiError> {
    match outcome {
        WorksOutcome::Done(n) => Ok(n),
        WorksOutcome::NoSuchFolder => Err(not_found()),
        WorksOutcome::NoSuchWork => Err(crate::access::no_such_work()),
    }
}

/// Put works in one of your (normal) folders, at the end. Every id must be a work you can see,
/// or nothing is added (404).
#[utoipa::path(
    post, path = "/api/v1/collections/{id}/works", operation_id = "add_collection_works", tag = "collections",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Folder id")),
    request_body = WorkIds,
    responses(
        (status = 200, body = AddedWorks),
        (status = 400, description = "Too many works, or the folder is a smart folder (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "It is shared with you read-only (`read_only`) or CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such folder or work", body = ErrorBody),
    )
)]
pub(crate) async fn add_works(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<i64>,
    ApiJson(req): ApiJson<WorkIds>,
) -> Result<Json<AddedWorks>, ApiError> {
    let found = folder(&state, &user, id, true).await?;
    if found.is_smart() {
        return Err(ApiError::bad_request(
            "invalid_request",
            "A smart folder gets its works from its filter; you cannot add works to it.",
        ));
    }
    let outcome =
        collections::add_works(&state.db, &user.access, id, &req.work_ids, unix_now()).await?;
    Ok(Json(AddedWorks {
        added: works_outcome(outcome)?,
    }))
}

/// Take a work out of one of your folders.
#[utoipa::path(
    delete, path = "/api/v1/collections/{id}/works/{work_id}", operation_id = "remove_collection_work", tag = "collections",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Folder id"), ("work_id" = i64, Path, description = "Work id")),
    responses(
        (status = 204, description = "Removed"),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "It is shared with you read-only (`read_only`) or CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such folder, or the work is not in it", body = ErrorBody),
    )
)]
pub(crate) async fn remove_work(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath((id, work_id)): ApiPath<(i64, i64)>,
) -> Result<StatusCode, ApiError> {
    folder(&state, &user, id, true).await?;
    crate::access::require_work(&state, &user.access, work_id).await?;
    if collections::remove_work(&state.db, user.id, id, work_id, unix_now()).await? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::not_found("That work is not in this folder."))
    }
}

/// Set the order of a reading list. The listed works come first, in this order; works of the
/// folder that are not listed follow in their old order. Only for a folder with `ordered`.
#[utoipa::path(
    put, path = "/api/v1/collections/{id}/order", operation_id = "set_collection_order", tag = "collections",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Folder id")),
    request_body = WorkIds,
    responses(
        (status = 204, description = "Done"),
        (status = 400, description = "Not a reading list, or a work that is not in the folder (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "It is shared with you read-only (`read_only`) or CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such folder", body = ErrorBody),
    )
)]
pub(crate) async fn set_order(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<i64>,
    ApiJson(req): ApiJson<WorkIds>,
) -> Result<StatusCode, ApiError> {
    folder(&state, &user, id, true).await?;
    let wanted: std::collections::HashSet<i64> = req.work_ids.iter().copied().collect();
    if user
        .access
        .visible_work_ids(&state.db, &req.work_ids)
        .await?
        .len()
        != wanted.len()
    {
        return Err(crate::access::no_such_work());
    }
    let outcome = collections::set_order(&state.db, user.id, id, &req.work_ids, unix_now()).await?;
    works_outcome(outcome)?;
    Ok(StatusCode::NO_CONTENT)
}

/// What `POST /api/v1/collections/{id}/move` takes.
#[derive(Debug, Deserialize, ToSchema)]
pub struct MoveRequest {
    /// The folder to move it into (one of yours, a normal folder, not itself or inside itself);
    /// null for the top level.
    pub parent_id: Option<i64>,
}

/// Move one of your folders (with everything inside it) under another, or to the top. It becomes
/// the last of its new siblings.
#[utoipa::path(
    post, path = "/api/v1/collections/{id}/move", operation_id = "move_collection", tag = "collections",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Folder id")),
    request_body = MoveRequest,
    responses(
        (status = 200, body = CollectionInfo),
        (status = 400, description = "Into itself, into a smart folder, or more than 8 levels deep (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "It is shared with you read-only (`read_only`) or CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such folder", body = ErrorBody),
    )
)]
pub(crate) async fn move_to(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<i64>,
    ApiJson(req): ApiJson<MoveRequest>,
) -> Result<Json<CollectionInfo>, ApiError> {
    folder(&state, &user, id, true).await?;
    collections::move_to(&state.db, user.id, id, req.parent_id, unix_now())
        .await?
        .ok_or_else(not_found)?;
    Ok(Json(one_info(&state, &user, id).await?))
}
