//! Import of a reading history from Goodreads or StoryGraph (ADR 0039, slice 6). The file is the
//! body of the request; it is read in memory and not kept.

use std::time::Duration;

use axum::Json;
use axum::body::{Body, to_bytes};
use axum::extract::State;
use axum::http::StatusCode;
use db::imports::{self, Options, Plan, State as Matched, Undone};
use domain::import::{Book, FileError, MAX_BYTES, MAX_LINES, Row, Source};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::error::{ApiError, ApiPath, ApiQuery, ErrorBody};
use crate::session::AuthUser;
use crate::state::{AppState, unix_now};

/// What of the file to take over, besides dates and status. Each is on unless `false`.
#[derive(Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct ImportOptions {
    /// Stars and review texts.
    reviews: Option<bool>,
    /// Shelves (tags), as folders of the books that are in the library.
    shelves: Option<bool>,
    /// The want-to-read list.
    to_read: Option<bool>,
}

impl From<ImportOptions> for Options {
    fn from(o: ImportOptions) -> Self {
        Self {
            reviews: o.reviews.unwrap_or(true),
            shelves: o.shelves.unwrap_or(true),
            to_read: o.to_read.unwrap_or(true),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ImportSource {
    Goodreads,
    Storygraph,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ImportState {
    /// A book of the library; something is added to it.
    Library,
    /// A book that is not in the library; something is added for it, and only you see it.
    New,
    /// Everything the line says is there already.
    AlreadyThere,
    /// Not in the library, and it says nothing that is kept.
    Nothing,
    /// Not in the library, and your age limit hides books nobody has rated.
    AgeLimit,
    /// The line cannot be read: see `problem`.
    Unreadable,
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ImportProblem {
    NoTitle,
    /// Not UTF-8 text.
    NotText,
    Broken,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ImportLine {
    /// The line of the file it starts on.
    pub line: u64,
    pub title: String,
    pub author: Option<String>,
    pub state: ImportState,
    /// The book of the library it was matched with.
    pub work_id: Option<i64>,
    pub work_title: Option<String>,
    pub problem: Option<ImportProblem>,
}

#[derive(Debug, Default, Serialize, ToSchema)]
pub struct ImportCounts {
    pub lines: i64,
    /// Lines matched with a book of the library that gets something.
    pub library: i64,
    /// Lines for books that are not in the library.
    pub new: i64,
    pub already_there: i64,
    pub unreadable: i64,
    pub nothing: i64,
    pub age_limit: i64,
    /// Books that get something.
    pub books: i64,
    pub reads: i64,
    pub reviews: i64,
    /// Books put on shelves (once per shelf).
    pub shelved: i64,
    /// Books with shelves that are not in the library, so are put on none.
    pub shelves_left_out: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ImportPreview {
    pub source: ImportSource,
    pub counts: ImportCounts,
    /// The folders that books would be put in.
    pub shelves: Vec<String>,
    pub lines: Vec<ImportLine>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ImportResult {
    /// To take it back with; null when there was nothing to add.
    pub id: Option<i64>,
    pub source: ImportSource,
    pub counts: ImportCounts,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ImportInfo {
    pub id: i64,
    pub source: ImportSource,
    /// Unix seconds.
    pub created_at: i64,
    /// Unix seconds; null while it stands.
    pub undone_at: Option<i64>,
    /// Can be taken back until then; null once it cannot be.
    pub undo_until: Option<i64>,
    pub books: i64,
    pub reads: i64,
    pub reviews: i64,
    pub shelved: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ImportUndone {
    pub reads: i64,
    pub reviews: i64,
    pub shelved: i64,
}

/// The books of the file, and its unreadable lines.
struct Parsed {
    source: Source,
    books: Vec<Book>,
    unreadable: Vec<ImportLine>,
}

fn too_large() -> ApiError {
    ApiError::new(
        StatusCode::PAYLOAD_TOO_LARGE,
        "import_too_large",
        format!("The file is bigger than {} MB.", MAX_BYTES / (1024 * 1024)),
    )
}

/// The longest an upload may take. A phone that lost its network half way would else keep its user
/// from importing ("an import of yours is still running") until the connection is given up.
const UPLOAD_TIME: Duration = Duration::from_secs(3 * 60);

/// Read the body and parse it, off the async threads.
async fn parsed(body: Body) -> Result<Parsed, ApiError> {
    let bytes = tokio::time::timeout(UPLOAD_TIME, to_bytes(body, MAX_BYTES))
        .await
        .map_err(|_| ApiError::bad_request("invalid_request", "The file took too long to arrive."))?
        .map_err(|_| too_large())?;
    let (source, rows) = tokio::task::spawn_blocking(move || domain::import::parse(&bytes))
        .await
        .map_err(ApiError::internal)?
        .map_err(|e| match e {
            FileError::TooLarge => too_large(),
            FileError::TooManyLines => ApiError::bad_request(
                "too_many_lines",
                format!("The file has more than {MAX_LINES} lines."),
            ),
            FileError::UnknownFormat => ApiError::bad_request(
                "unknown_format",
                "This is not the CSV export of Goodreads or StoryGraph.",
            ),
        })?;
    let mut books = Vec::new();
    let mut unreadable = Vec::new();
    for row in rows {
        match row {
            Row::Book(book) => books.push(*book),
            Row::Unreadable {
                line,
                title,
                problem,
            } => unreadable.push(ImportLine {
                line,
                title,
                author: None,
                state: ImportState::Unreadable,
                work_id: None,
                work_title: None,
                problem: Some(match problem {
                    domain::import::Problem::NoTitle => ImportProblem::NoTitle,
                    domain::import::Problem::NotText => ImportProblem::NotText,
                    domain::import::Problem::Broken => ImportProblem::Broken,
                }),
            }),
        }
    }
    Ok(Parsed {
        source,
        books,
        unreadable,
    })
}

fn source_of(source: Source) -> ImportSource {
    match source {
        Source::Goodreads => ImportSource::Goodreads,
        Source::StoryGraph => ImportSource::Storygraph,
    }
}

/// The counts and the lines of a plan, with the unreadable ones in their places.
fn answer(plan: Plan, unreadable: Vec<ImportLine>) -> (ImportCounts, Vec<ImportLine>) {
    let mut lines: Vec<ImportLine> = plan
        .lines
        .into_iter()
        .map(|l| ImportLine {
            line: l.line,
            title: l.title,
            author: l.author,
            state: match l.state {
                Matched::Library => ImportState::Library,
                Matched::New => ImportState::New,
                Matched::AlreadyThere => ImportState::AlreadyThere,
                Matched::Nothing => ImportState::Nothing,
                Matched::AgeLimit => ImportState::AgeLimit,
            },
            work_id: l.work.as_ref().map(|(id, _)| *id),
            work_title: l.work.map(|(_, title)| title),
            problem: None,
        })
        .chain(unreadable)
        .collect();
    lines.sort_by_key(|l| l.line);
    let of = |state| {
        i64::try_from(lines.iter().filter(|l| l.state == state).count()).unwrap_or(i64::MAX)
    };
    let counts = ImportCounts {
        lines: i64::try_from(lines.len()).unwrap_or(i64::MAX),
        library: of(ImportState::Library),
        new: of(ImportState::New),
        already_there: of(ImportState::AlreadyThere),
        unreadable: of(ImportState::Unreadable),
        nothing: of(ImportState::Nothing),
        age_limit: of(ImportState::AgeLimit),
        books: plan.books,
        reads: plan.reads,
        reviews: plan.reviews,
        shelved: plan.shelved,
        shelves_left_out: plan.shelves_left_out,
    };
    (counts, lines)
}

/// The user's turn to import: one at a time, and not too often.
fn turn(state: &AppState, user: i64) -> Result<impl Drop + use<>, ApiError> {
    let running = state.import_turn(user).ok_or_else(|| {
        ApiError::new(
            StatusCode::CONFLICT,
            "import_running",
            "An import of yours is still running.",
        )
    })?;
    state.import_limiter.take(user).map_err(|secs| {
        ApiError::new(
            StatusCode::TOO_MANY_REQUESTS,
            "rate_limited",
            "You imported too often. Try again in a few minutes.",
        )
        .with_retry_after(secs)
    })?;
    Ok(running)
}

/// What importing a file would do. The body is the CSV file; nothing is stored.
#[utoipa::path(
    post, path = "/api/v1/me/imports/preview", operation_id = "preview_import", tag = "reviews",
    security(("bearer" = []), ("cookie" = [])),
    params(ImportOptions),
    request_body(content = String, content_type = "text/csv", description = "The export of Goodreads or StoryGraph, at most 10 MB and 20,000 lines"),
    responses(
        (status = 200, body = ImportPreview),
        (status = 400, description = "Not such an export (`unknown_format`) or too many lines (`too_many_lines`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 409, description = "Another import of yours is running (`import_running`)", body = ErrorBody),
        (status = 413, description = "Bigger than 10 MB (`import_too_large`)", body = ErrorBody),
        (status = 429, description = "Too often (`rate_limited`); see `Retry-After`", body = ErrorBody),
    )
)]
pub(crate) async fn preview(
    State(state): State<AppState>,
    user: AuthUser,
    ApiQuery(options): ApiQuery<ImportOptions>,
    body: Body,
) -> Result<Json<ImportPreview>, ApiError> {
    let _turn = turn(&state, user.id)?;
    let file = parsed(body).await?;
    let plan = imports::preview(&state.db, &user.access, &file.books, options.into()).await?;
    let shelves = plan.shelves.clone();
    let (counts, lines) = answer(plan, file.unreadable);
    Ok(Json(ImportPreview {
        source: source_of(file.source),
        counts,
        shelves,
        lines,
    }))
}

/// Import a file. Nothing that is there is overwritten, and the same file again adds nothing.
#[utoipa::path(
    post, path = "/api/v1/me/imports", operation_id = "create_import", tag = "reviews",
    security(("bearer" = []), ("cookie" = [])),
    params(ImportOptions),
    request_body(content = String, content_type = "text/csv", description = "The export of Goodreads or StoryGraph, at most 10 MB and 20,000 lines"),
    responses(
        (status = 200, body = ImportResult),
        (status = 400, description = "Not such an export (`unknown_format`) or too many lines (`too_many_lines`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 409, description = "Another import of yours is running (`import_running`)", body = ErrorBody),
        (status = 413, description = "Bigger than 10 MB (`import_too_large`)", body = ErrorBody),
        (status = 429, description = "Too often (`rate_limited`); see `Retry-After`", body = ErrorBody),
    )
)]
pub(crate) async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    ApiQuery(options): ApiQuery<ImportOptions>,
    body: Body,
) -> Result<Json<ImportResult>, ApiError> {
    let turn = turn(&state, user.id)?;
    let file = parsed(body).await?;
    // In its own task: a client that goes away does not stop it half way, and the turn lasts as
    // long as the work.
    let task = tokio::spawn(async move {
        let _turn = turn;
        let (id, plan) = imports::run(
            &state.db,
            &user.access,
            file.source,
            &file.books,
            options.into(),
            unix_now(),
        )
        .await?;
        let (counts, _) = answer(plan, file.unreadable);
        Ok::<_, ApiError>(ImportResult {
            id,
            source: source_of(file.source),
            counts,
        })
    });
    Ok(Json(task.await.map_err(ApiError::internal)??))
}

/// Your imports, newest first.
#[utoipa::path(
    get, path = "/api/v1/me/imports", operation_id = "list_imports", tag = "reviews",
    security(("bearer" = []), ("cookie" = [])),
    responses(
        (status = 200, body = [ImportInfo]),
        (status = 401, description = "Not signed in", body = ErrorBody),
    )
)]
pub(crate) async fn list(
    State(state): State<AppState>,
    user: AuthUser,
) -> Result<Json<Vec<ImportInfo>>, ApiError> {
    let now = unix_now();
    let rows = imports::list(&state.db, user.id).await?;
    Ok(Json(
        rows.into_iter()
            .map(|i| ImportInfo {
                id: i.id,
                source: if i.source == "storygraph" {
                    ImportSource::Storygraph
                } else {
                    ImportSource::Goodreads
                },
                created_at: i.created_at,
                undone_at: i.undone_at,
                undo_until: Some(i.created_at + imports::UNDO_SECS)
                    .filter(|&until| i.undone_at.is_none() && until >= now),
                books: i.books,
                reads: i.reads,
                reviews: i.reviews,
                shelved: i.shelved,
            })
            .collect(),
    ))
}

/// Take an import back, for 30 days. What was changed since stays.
#[utoipa::path(
    delete, path = "/api/v1/me/imports/{id}", operation_id = "undo_import", tag = "reviews",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path)),
    responses(
        (status = 200, body = ImportUndone),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such import of yours, or taken back already", body = ErrorBody),
        (status = 409, description = "Older than 30 days (`too_late`)", body = ErrorBody),
    )
)]
pub(crate) async fn undo(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<i64>,
) -> Result<Json<ImportUndone>, ApiError> {
    match imports::undo(&state.db, user.id, id, unix_now()).await? {
        Undone::Done {
            reads,
            reviews,
            shelved,
        } => Ok(Json(ImportUndone {
            reads,
            reviews,
            shelved,
        })),
        Undone::NotFound => Err(ApiError::not_found("No such import.")),
        Undone::TooLate => Err(ApiError::new(
            StatusCode::CONFLICT,
            "too_late",
            "An import can be taken back for 30 days only.",
        )),
    }
}
