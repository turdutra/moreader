//! Metadata matching for admins: the Inbox (works that need a person), candidates from the
//! providers, applying a candidate, and "no match".
//!
//! The work is done by [`matcher::Matcher`] (see its docs for the rules); these routes only turn
//! its answers into JSON. Candidates are shown with their cover through
//! `GET /api/v1/candidates/cover`, because the browser may not contact the providers (the CSP
//! allows images from this server only, and it would tell them who is looking).

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use db::matching as store;
use matcher::{Candidate, MatchOutcome};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::error::{ApiError, ApiJson, ApiPath, ApiQuery, ErrorBody};
use crate::scan::QuarantinedFile;
use crate::session::AdminUser;
use crate::state::{AppState, unix_now};
use crate::works::{ContributorInfo, ItemKind, WorkDetail, load_detail};

/// Where a work is in metadata matching.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum MatchState {
    /// Not matched yet; the background job will look at it.
    Unmatched,
    /// A candidate was good enough and was applied without asking.
    AutoMatched,
    /// Nothing was clearly right: a person must choose (the Inbox).
    NeedsReview,
    /// A person chose a candidate.
    Confirmed,
    /// A person said there is nothing to match.
    NoMatch,
}

impl From<store::MatchState> for MatchState {
    fn from(s: store::MatchState) -> Self {
        match s {
            store::MatchState::Unmatched => Self::Unmatched,
            store::MatchState::AutoMatched => Self::AutoMatched,
            store::MatchState::NeedsReview => Self::NeedsReview,
            store::MatchState::Confirmed => Self::Confirmed,
            store::MatchState::NoMatch => Self::NoMatch,
        }
    }
}

/// A possible identity for a book, from one provider.
#[derive(Debug, Serialize, ToSchema)]
pub struct CandidateInfo {
    /// The provider's name (`openlibrary`, `googlebooks`, `hardcover`, `audnexus`).
    pub provider: String,
    /// The id at that provider.
    pub external_id: String,
    /// How well it fits the work, 0 to 1.
    pub score: f64,
    pub title: String,
    pub subtitle: Option<String>,
    pub authors: Vec<String>,
    pub narrators: Vec<String>,
    pub series: Option<String>,
    pub series_index: Option<f64>,
    /// Plain text, cut to 1000 characters.
    pub description: Option<String>,
    pub language: Option<String>,
    pub published_year: Option<i64>,
    pub isbn: Option<String>,
    pub asin: Option<String>,
    /// Where to get the cover (through this server), or null when the provider has none.
    pub cover_url: Option<String>,
}

const DESCRIPTION_CHARS: usize = 1000;
const QUARANTINE_LIMIT: i64 = 200;

impl CandidateInfo {
    fn new(work_id: i64, score: f64, c: &Candidate) -> Self {
        let description = c.description.as_ref().map(|d| {
            let mut text: String = d.chars().take(DESCRIPTION_CHARS).collect();
            if d.chars().count() > DESCRIPTION_CHARS {
                text.push('…');
            }
            text
        });
        Self {
            provider: c.provider.clone(),
            external_id: c.external_id.clone(),
            score,
            title: c.title.clone(),
            subtitle: c.subtitle.clone(),
            authors: c.authors.clone(),
            narrators: c.narrators.clone(),
            series: c.series.clone(),
            series_index: c.series_index.map(f64::from),
            description,
            language: c.language.clone(),
            published_year: c.published_year.map(i64::from),
            isbn: c.isbn13.clone().or_else(|| c.isbn10.clone()),
            asin: c.asin.clone(),
            cover_url: (!c.cover_urls.is_empty()).then(|| {
                format!(
                    "/api/v1/candidates/cover?work_id={work_id}&provider={}&external_id={}",
                    percent(&c.provider),
                    percent(&c.external_id)
                )
            }),
        }
    }
}

/// Percent-encode a query value.
fn percent(text: &str) -> String {
    percent_encoding::utf8_percent_encode(text, percent_encoding::NON_ALPHANUMERIC).to_string()
}

/// One file or folder of an item, as the Inbox shows where a book comes from.
#[derive(Debug, Serialize, ToSchema)]
pub struct InboxItem {
    pub id: i64,
    pub kind: ItemKind,
    pub library: String,
    /// The file, or the folder of an audiobook, relative to the library folder.
    pub path: String,
    /// The first files (at most 5; audiobooks may have hundreds).
    pub files: Vec<String>,
    pub files_count: i64,
}

/// A work that waits for a person.
#[derive(Debug, Serialize, ToSchema)]
pub struct InboxEntry {
    pub work_id: i64,
    pub title: String,
    pub subtitle: Option<String>,
    pub authors: Vec<ContributorInfo>,
    pub cover_url: Option<String>,
    pub state: MatchState,
    /// The score of the best candidate, if there is one.
    pub best_score: Option<f64>,
    pub items: Vec<InboxItem>,
    /// Best first (at most 5).
    pub candidates: Vec<CandidateInfo>,
}

/// One page of the Inbox.
#[derive(Debug, Serialize, ToSchema)]
pub struct InboxPage {
    /// How many works wait in all (the badge in the admin menu).
    pub total: i64,
    pub limit: i64,
    pub offset: i64,
    pub items: Vec<InboxEntry>,
    /// Files no scan will read until an admin retries them, newest first (at most 200; not
    /// paged and not counted in `total`).
    pub quarantined: Vec<QuarantinedFile>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct InboxQuery {
    /// Page size, 0 to 100 (default 20). 0 only asks for the total.
    limit: Option<i64>,
    offset: Option<i64>,
}

fn no_matcher() -> ApiError {
    ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "metadata_unavailable",
        "Metadata matching is not available on this server.",
    )
}

pub(crate) fn matcher_error(e: matcher::Error) -> ApiError {
    match e {
        matcher::Error::NoSuchWork => ApiError::not_found("No such work."),
        matcher::Error::LookupsDisabled => ApiError::conflict(
            "lookups_disabled",
            "Online lookups are turned off for this library.",
        ),
        matcher::Error::CandidateGone { .. } => ApiError::new(
            StatusCode::NOT_FOUND,
            "candidate_gone",
            "That candidate is no longer known. Search again.",
        ),
        other => ApiError::internal(other),
    }
}

/// The works that need a person to choose: oldest first, with their candidates and where their
/// files are.
#[utoipa::path(
    get, path = "/api/v1/inbox", operation_id = "list_inbox", tag = "metadata",
    security(("bearer" = []), ("cookie" = [])),
    params(InboxQuery),
    responses(
        (status = 200, body = InboxPage),
        (status = 400, description = "Bad paging (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Not an admin (`admin_required`)", body = ErrorBody),
    )
)]
pub(crate) async fn inbox(
    State(state): State<AppState>,
    _admin: AdminUser,
    ApiQuery(query): ApiQuery<InboxQuery>,
) -> Result<Json<InboxPage>, ApiError> {
    let limit = query.limit.unwrap_or(20);
    let offset = query.offset.unwrap_or(0);
    if !(0..=100).contains(&limit) || offset < 0 {
        return Err(ApiError::bad_request(
            "invalid_request",
            "limit must be 0 to 100 and offset at least 0.",
        ));
    }
    let db = &state.db;
    let total = store::needs_review_count(db).await?;
    let quarantined = db::quarantine::list(db, QUARANTINE_LIMIT)
        .await?
        .into_iter()
        .map(Into::into)
        .collect();
    let mut items = Vec::new();
    if limit > 0 {
        for m in store::needs_review(db, limit, offset).await? {
            if let Some(entry) = inbox_entry(&state, &m).await? {
                items.push(entry);
            }
        }
    }
    Ok(Json(InboxPage {
        total,
        limit,
        offset,
        items,
        quarantined,
    }))
}

async fn inbox_entry(
    state: &AppState,
    m: &store::WorkMatch,
) -> Result<Option<InboxEntry>, ApiError> {
    let db = &state.db;
    let Some(found) = db::works::get(db, m.work_id).await? else {
        return Ok(None);
    };
    let mut items = Vec::new();
    for item in db::items::for_work(db, m.work_id).await? {
        let library = db::libraries::get(db, item.library_id)
            .await?
            .map_or_else(String::new, |l| l.name);
        let files = db::items::files(db, item.id).await?;
        items.push(InboxItem {
            id: item.id,
            kind: item.kind.into(),
            library,
            path: item.root_path,
            files_count: i64::try_from(files.len()).unwrap_or(i64::MAX),
            files: files.into_iter().take(5).map(|f| f.path).collect(),
        });
    }
    let candidates = store::candidates(db, m.work_id)
        .await?
        .into_iter()
        .filter_map(|s| {
            let c: Candidate = serde_json::from_str(&s.candidate_json).ok()?;
            Some(CandidateInfo::new(m.work_id, s.score, &c))
        })
        .collect();
    let has_cover = db::covers::get(db, m.work_id).await?.is_some();
    Ok(Some(InboxEntry {
        work_id: m.work_id,
        title: found.work.title,
        subtitle: found.work.subtitle,
        authors: found.authors.into_iter().map(Into::into).collect(),
        cover_url: has_cover.then(|| format!("/api/v1/works/{}/cover", m.work_id)),
        state: m.state.into(),
        best_score: m.score,
        items,
        candidates,
    }))
}

/// What a re-run of the match did.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum MatchResult {
    /// A candidate was good enough and was applied.
    Applied,
    /// Nothing was clearly right: the work is in the Inbox with the best candidates.
    NeedsReview,
    /// A provider could not be reached; nothing was changed. Try again later.
    Failed,
    /// No metadata provider is enabled.
    NoProviders,
}

/// The answer of `POST /api/v1/works/{id}/match`.
#[derive(Debug, Serialize, ToSchema)]
pub struct MatchResponse {
    pub result: MatchResult,
    /// What went wrong (`failed`), or which candidate was applied.
    pub message: Option<String>,
    /// The work as it is now.
    pub work: WorkDetail,
}

/// Look the work up again at the providers (ISBN/ASIN first, then title and author) and apply
/// the best candidate if it is clearly right, else put the work in the Inbox. Fields a person
/// locked are never changed. Works that were already confirmed are matched again too.
#[utoipa::path(
    post, path = "/api/v1/works/{id}/match", operation_id = "match_work", tag = "metadata",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Work id")),
    responses(
        (status = 200, body = MatchResponse),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Not an admin (`admin_required`) or CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such work", body = ErrorBody),
        (status = 409, description = "Online lookups are turned off for this library (`lookups_disabled`)", body = ErrorBody),
        (status = 503, description = "Matching is not set up (`metadata_unavailable`)", body = ErrorBody),
    )
)]
pub(crate) async fn match_work(
    State(state): State<AppState>,
    admin: AdminUser,
    ApiPath(id): ApiPath<i64>,
) -> Result<Json<MatchResponse>, ApiError> {
    let matcher = state.matcher().ok_or_else(no_matcher)?;
    let outcome = matcher
        .match_work(id, true, unix_now())
        .await
        .map_err(matcher_error)?;
    let (result, message) = match outcome {
        MatchOutcome::Applied {
            provider,
            external_id,
            score,
        } => (
            MatchResult::Applied,
            Some(format!("{provider} {external_id} (score {score:.2})")),
        ),
        MatchOutcome::NeedsReview { .. } => (MatchResult::NeedsReview, None),
        MatchOutcome::Failed { error } | MatchOutcome::Deferred { error, .. } => {
            (MatchResult::Failed, Some(error))
        }
        MatchOutcome::NoProviders => (MatchResult::NoProviders, None),
        MatchOutcome::LookupsDisabled => {
            return Err(matcher_error(matcher::Error::LookupsDisabled));
        }
        MatchOutcome::WorkGone => return Err(matcher_error(matcher::Error::NoSuchWork)),
        MatchOutcome::Skipped { .. } => (MatchResult::Failed, Some("not run".to_owned())),
    };
    Ok(Json(MatchResponse {
        result,
        message,
        work: load_detail(&state.db, &admin.access, id).await?,
    }))
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CandidatesQuery {
    /// Words to search for instead of the work's title.
    q: Option<String>,
    /// An author to search for instead of the work's.
    author: Option<String>,
}

/// The result of a manual search.
#[derive(Debug, Serialize, ToSchema)]
pub struct CandidateList {
    /// Best first.
    pub candidates: Vec<CandidateInfo>,
    /// One line for each provider that failed, so an empty list can be told from an outage.
    pub errors: Vec<String>,
}

const MAX_SEARCH_CHARS: usize = 200;

/// Search the providers by hand, for a work. `q` and `author` replace the work's own title and
/// author (and then its ISBN/ASIN are not used). Nothing is stored: pick a result with
/// `POST /api/v1/works/{id}/apply` (soon after, results are only kept in memory).
#[utoipa::path(
    get, path = "/api/v1/works/{id}/candidates", operation_id = "search_candidates", tag = "metadata",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Work id"), CandidatesQuery),
    responses(
        (status = 200, body = CandidateList),
        (status = 400, description = "A search text is too long (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Not an admin (`admin_required`)", body = ErrorBody),
        (status = 404, description = "No such work", body = ErrorBody),
        (status = 409, description = "Online lookups are turned off for this library (`lookups_disabled`)", body = ErrorBody),
        (status = 503, description = "Matching is not set up (`metadata_unavailable`)", body = ErrorBody),
    )
)]
pub(crate) async fn candidates(
    State(state): State<AppState>,
    _admin: AdminUser,
    ApiPath(id): ApiPath<i64>,
    ApiQuery(query): ApiQuery<CandidatesQuery>,
) -> Result<Json<CandidateList>, ApiError> {
    for text in [&query.q, &query.author].into_iter().flatten() {
        if text.chars().count() > MAX_SEARCH_CHARS {
            return Err(ApiError::bad_request(
                "invalid_request",
                format!("A search text can have at most {MAX_SEARCH_CHARS} characters."),
            ));
        }
    }
    let matcher = state.matcher().ok_or_else(no_matcher)?;
    let found = matcher
        .search(id, query.q.as_deref(), query.author.as_deref())
        .await
        .map_err(matcher_error)?;
    Ok(Json(CandidateList {
        candidates: found
            .candidates
            .iter()
            .map(|c| CandidateInfo::new(id, f64::from(c.score), &c.candidate))
            .collect(),
        errors: found.errors,
    }))
}

/// Which candidate to apply.
#[derive(Debug, Deserialize, ToSchema)]
pub struct ApplyRequest {
    pub provider: String,
    pub external_id: String,
}

/// Apply a candidate to a work: fills empty fields and overwrites the ones a person has not
/// locked (title, subtitle, description, series, language, year, ISBN/ASIN, authors, narrators),
/// downloads the cover unless it is locked, and marks the work `confirmed`. The candidate comes
/// from the Inbox or a recent search; the provider is asked for a fresh copy when it can be.
#[utoipa::path(
    post, path = "/api/v1/works/{id}/apply", operation_id = "apply_candidate", tag = "metadata",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Work id")),
    request_body = ApplyRequest,
    responses(
        (status = 200, description = "The work as it is now", body = WorkDetail),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Not an admin (`admin_required`) or CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such work, or the candidate is not known any more (`candidate_gone`: search again)", body = ErrorBody),
        (status = 409, description = "Online lookups are turned off for this library (`lookups_disabled`)", body = ErrorBody),
        (status = 503, description = "Matching is not set up (`metadata_unavailable`)", body = ErrorBody),
    )
)]
pub(crate) async fn apply(
    State(state): State<AppState>,
    admin: AdminUser,
    ApiPath(id): ApiPath<i64>,
    ApiJson(req): ApiJson<ApplyRequest>,
) -> Result<Json<WorkDetail>, ApiError> {
    let matcher = state.matcher().ok_or_else(no_matcher)?;
    matcher
        .apply(id, &req.provider, &req.external_id, unix_now())
        .await
        .map_err(matcher_error)?;
    Ok(Json(load_detail(&state.db, &admin.access, id).await?))
}

/// Say that a work has no match: it leaves the Inbox and the background job leaves it alone
/// (a manual match or `POST /api/v1/works/{id}/match` still works).
#[utoipa::path(
    post, path = "/api/v1/works/{id}/no-match", operation_id = "mark_no_match", tag = "metadata",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Work id")),
    responses(
        (status = 204, description = "Marked"),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Not an admin (`admin_required`) or CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such work", body = ErrorBody),
    )
)]
pub(crate) async fn no_match(
    State(state): State<AppState>,
    _admin: AdminUser,
    ApiPath(id): ApiPath<i64>,
) -> Result<StatusCode, ApiError> {
    if db::works::get(&state.db, id).await?.is_none() {
        return Err(ApiError::not_found("No such work."));
    }
    let now = unix_now();
    db::matching::clear_candidates(&state.db, id).await?;
    db::matching::set_match(&state.db, id, store::MatchState::NoMatch, None, now).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CandidateCoverQuery {
    work_id: i64,
    provider: String,
    external_id: String,
}

/// The cover image of a candidate, fetched by the server (never by the browser). Only for
/// candidates the server knows from the Inbox or a recent search.
#[utoipa::path(
    get, path = "/api/v1/candidates/cover", operation_id = "get_candidate_cover", tag = "metadata",
    security(("bearer" = []), ("cookie" = [])),
    params(CandidateCoverQuery),
    responses(
        (status = 200, description = "The image", content_type = "image/*", body = crate::files::Binary),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Not an admin (`admin_required`)", body = ErrorBody),
        (status = 404, description = "Unknown candidate, no cover or it cannot be fetched (`no_cover`)", body = ErrorBody),
        (status = 503, description = "Matching is not set up (`metadata_unavailable`)", body = ErrorBody),
    )
)]
pub(crate) async fn candidate_cover(
    State(state): State<AppState>,
    _admin: AdminUser,
    ApiQuery(query): ApiQuery<CandidateCoverQuery>,
) -> Result<Response, ApiError> {
    let matcher = state.matcher().ok_or_else(no_matcher)?;
    let image = matcher
        .candidate_cover(query.work_id, &query.provider, &query.external_id)
        .await
        .ok_or_else(|| {
            ApiError::new(
                StatusCode::NOT_FOUND,
                "no_cover",
                "This candidate has no cover.",
            )
        })?;
    let mut headers = HeaderMap::new();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(image.mime));
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=3600"),
    );
    Ok((headers, image.bytes).into_response())
}
