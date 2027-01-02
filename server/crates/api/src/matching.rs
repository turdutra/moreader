//! Metadata matching: where one work stands (stored candidates, files), candidates from the
//! providers, applying a candidate, and "no match". The books that need a person are found with
//! the `match_state` filter of the works list.
//!
//! These are for those who may identify books ([`IdentifyUser`], ADR 0022: admins and users with
//! the permission), on works they can see ([`access::require_work`]); everyone else gets 404.
//! Running the automatic match again (`POST /works/{id}/match`) stays with the admin: no person
//! picks the candidate there.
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
use matcher::comics::LookedUp;
use matcher::{Candidate, MatchOutcome};
use metadata::providers::anilist;
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::access;
use crate::error::{ApiError, ApiJson, ApiPath, ApiQuery, ErrorBody};
use crate::scan::QuarantinedFile;
use crate::session::{AdminUser, IdentifyUser};
use crate::state::{AppState, unix_now};
use crate::works::{ItemKind, WorkDetail, load_detail};

/// Where a work is in metadata matching.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum MatchState {
    /// Not matched yet; the background job will look at it.
    Unmatched,
    /// A candidate was good enough and was applied without asking.
    AutoMatched,
    /// Nothing was clearly right: a person must choose.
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
    /// The provider's name (`openlibrary`, `googlebooks`, `hardcover`, `audnexus`, `anilist` for comics).
    pub provider: String,
    /// The id at that provider.
    pub external_id: String,
    /// How well it fits the work, 0 to 1.
    pub score: f64,
    /// For a comic in a series, the title of the series.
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
pub(crate) const QUARANTINE_LIMIT: i64 = 200;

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

/// A decision about a series changes the ratings of all its volumes. Someone with an age limit
/// could so take the 18 off volumes they may not see: refused (like a work that is not there)
/// when the series is matched to an adult title or has a volume their limit hides.
async fn require_no_rating_lift(
    state: &AppState,
    access: &db::access::Access,
    target: db::comics::Target,
) -> Result<(), ApiError> {
    if !access.has_age_limit() {
        return Ok(());
    }
    let adult = db::comics::get(&state.db, target)
        .await?
        .and_then(|m| m.candidate_json)
        .and_then(|json| serde_json::from_str::<Candidate>(&json).ok())
        .is_some_and(|c| anilist::is_adult(&c));
    if adult || db::comics::hidden_by_age(&state.db, access, target).await? {
        return Err(access::no_such_work());
    }
    Ok(())
}

/// Adult titles of AniList are not shown to a user with an age limit.
fn may_offer(access: &db::access::Access, candidate: &Candidate) -> bool {
    !(access.has_age_limit() && candidate.provider == anilist::NAME && anilist::is_adult(candidate))
}

/// Percent-encode a query value.
fn percent(text: &str) -> String {
    percent_encoding::utf8_percent_encode(text, percent_encoding::NON_ALPHANUMERIC).to_string()
}

/// One file or folder of an item: where a book comes from.
#[derive(Debug, Serialize, ToSchema)]
pub struct MatchItem {
    pub id: i64,
    pub kind: ItemKind,
    pub library: String,
    /// The file, or the folder of an audiobook, relative to the library folder. Only its name
    /// for a user who is not an admin.
    pub path: String,
    /// The first files (at most 5; audiobooks may have hundreds). Only their names for a user
    /// who is not an admin.
    pub files: Vec<String>,
    pub files_count: i64,
}

/// Where one work stands in metadata matching, with what a person needs to settle it.
#[derive(Debug, Serialize, ToSchema)]
pub struct WorkMatchInfo {
    /// Null if the work was never looked at.
    pub state: Option<MatchState>,
    /// The score of the best candidate, if there is one.
    pub best_score: Option<f64>,
    pub items: Vec<MatchItem>,
    /// The candidates stored by the last match (at most 5), best first.
    pub candidates: Vec<CandidateInfo>,
    /// Files of this book that no scan reads until an admin retries them. Admins only: empty for
    /// others.
    pub quarantined: Vec<QuarantinedFile>,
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

/// Where a work stands in matching: its state, the stored candidates, where its files are and,
/// for admins, which of them the scanner set aside. Only the files you may access are listed.
#[utoipa::path(
    get, path = "/api/v1/works/{id}/match", operation_id = "get_work_match", tag = "metadata",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Work id")),
    responses(
        (status = 200, body = WorkMatchInfo),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "No such work, or you may not identify books", body = ErrorBody),
    )
)]
pub(crate) async fn work_match(
    State(state): State<AppState>,
    user: IdentifyUser,
    ApiPath(id): ApiPath<i64>,
) -> Result<Json<WorkMatchInfo>, ApiError> {
    access::require_work(&state, &user.access, id).await?;
    let db = &state.db;
    let admin = user.is_admin();
    let found = store::get_match(db, id).await?;
    let set_aside = if admin {
        db::quarantine::list(db, QUARANTINE_LIMIT).await?
    } else {
        Vec::new()
    };
    // Where files are on the server is the admin's business; others get the file names.
    let shown = |path: String| {
        if admin {
            path
        } else {
            path.rsplit('/').next().unwrap_or_default().to_owned()
        }
    };
    let mut items = Vec::new();
    let mut quarantined = Vec::new();
    for item in db::items::for_work_visible(db, &user.access, id).await? {
        let library = db::libraries::get(db, item.library_id)
            .await?
            .map_or_else(String::new, |l| l.name);
        let files = db::items::files(db, item.id).await?;
        // A set-aside file of this book: one of its files, or inside its folder.
        let inside = format!("{}/", item.root_path);
        for q in &set_aside {
            let is_ours = q.library_id == item.library_id
                && (files.iter().any(|f| f.path.as_bytes() == q.path)
                    || q.path == item.root_path.as_bytes()
                    || (!item.root_path.is_empty() && q.path.starts_with(inside.as_bytes())));
            if is_ours && !quarantined.iter().any(|x: &QuarantinedFile| x.id == q.id) {
                quarantined.push(q.clone().into());
            }
        }
        items.push(MatchItem {
            id: item.id,
            kind: item.kind.into(),
            library,
            path: shown(item.root_path),
            files_count: i64::try_from(files.len()).unwrap_or(i64::MAX),
            files: files.into_iter().take(5).map(|f| shown(f.path)).collect(),
        });
    }
    // A comic's match and candidates are those of its series.
    let target = match state.matcher() {
        Some(matcher) => matcher.comic_target(id).await?,
        None => None,
    };
    let (match_state, best_score, stored) = match target {
        Some(target) => {
            let found = db::comics::get(db, target).await?;
            let stored = db::comics::candidates(db, target)
                .await?
                .into_iter()
                .map(|c| (c.score, c.candidate_json))
                .collect::<Vec<_>>();
            // Unsure is not "needs review" for a comic.
            let kept = found.filter(|m| m.is_matched() || m.state == store::MatchState::NoMatch);
            (
                kept.as_ref().map(|m| m.state.into()),
                kept.and_then(|m| m.score),
                stored,
            )
        }
        None => {
            let stored = store::candidates(db, id)
                .await?
                .into_iter()
                .map(|c| (c.score, c.candidate_json))
                .collect();
            (
                found.as_ref().map(|m| m.state.into()),
                found.and_then(|m| m.score),
                stored,
            )
        }
    };
    let candidates = stored
        .into_iter()
        .filter_map(|(score, json)| {
            let c: Candidate = serde_json::from_str(&json).ok()?;
            may_offer(&user.access, &c).then(|| CandidateInfo::new(id, score, &c))
        })
        .collect();
    Ok(Json(WorkMatchInfo {
        state: match_state,
        best_score,
        items,
        candidates,
        quarantined,
    }))
}

/// What a re-run of the match did.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum MatchResult {
    /// A candidate was good enough and was applied.
    Applied,
    /// Nothing was clearly right: the work needs review, with the best candidates stored.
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
/// the best candidate if it is clearly right, else mark the work as needing review. Fields a person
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
    // No provider is told of a book that another user imported (ADR 0014).
    crate::access::require_work(&state, &admin.access, id).await?;
    let matcher = state.matcher().ok_or_else(no_matcher)?;
    if let Some(target) = matcher.comic_target(id).await? {
        if !matcher.has_anilist() {
            return Ok(Json(MatchResponse {
                result: MatchResult::NoProviders,
                message: None,
                work: load_detail(&state.db, &admin.access, id).await?,
            }));
        }
        if !store::lookups_allowed(&state.db, id).await? {
            return Err(matcher_error(matcher::Error::LookupsDisabled));
        }
        let (result, message) = match matcher
            .look_up_comic(target, true, unix_now())
            .await
            .map_err(matcher_error)?
        {
            LookedUp::Matched(entry) => (MatchResult::Applied, Some(format!("anilist {entry}"))),
            LookedUp::Unsure => (MatchResult::NeedsReview, None),
            LookedUp::Failed { error, .. } => (MatchResult::Failed, Some(error)),
            LookedUp::Skipped => (MatchResult::Failed, Some("not run".to_owned())),
        };
        return Ok(Json(MatchResponse {
            result,
            message,
            work: load_detail(&state.db, &admin.access, id).await?,
        }));
    }
    let outcome = matcher
        .match_work(id, true, unix_now())
        .await
        .map_err(matcher_error)?;
    state.trigger_matching();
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
    /// An ISBN-10 or ISBN-13 (hyphens allowed) to look up first; the title and author search
    /// runs when it finds nothing that fits.
    isbn: Option<String>,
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

/// Search the providers by hand, for a work. `q`, `author` and `isbn` replace the work's own
/// title, author and ISBN/ASIN. Nothing is stored: pick a result with
/// `POST /api/v1/works/{id}/apply` (soon after, results are only kept in memory). Each user can
/// search 30 times in 5 minutes.
#[utoipa::path(
    get, path = "/api/v1/works/{id}/candidates", operation_id = "search_candidates", tag = "metadata",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Work id"), CandidatesQuery),
    responses(
        (status = 200, body = CandidateList),
        (status = 400, description = "A search text is too long (`invalid_request`) or the ISBN is not one (`invalid_isbn`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "No such work, or you may not identify books", body = ErrorBody),
        (status = 409, description = "Online lookups are turned off for this library (`lookups_disabled`)", body = ErrorBody),
        (status = 429, description = "You searched too often (`rate_limited`); see `Retry-After`", body = ErrorBody),
        (status = 503, description = "Matching is not set up (`metadata_unavailable`)", body = ErrorBody),
    )
)]
pub(crate) async fn candidates(
    State(state): State<AppState>,
    user: IdentifyUser,
    ApiPath(id): ApiPath<i64>,
    ApiQuery(query): ApiQuery<CandidatesQuery>,
) -> Result<Json<CandidateList>, ApiError> {
    access::require_work(&state, &user.access, id).await?;
    for text in [&query.q, &query.author, &query.isbn].into_iter().flatten() {
        if text.chars().count() > MAX_SEARCH_CHARS {
            return Err(ApiError::bad_request(
                "invalid_request",
                format!("A search text can have at most {MAX_SEARCH_CHARS} characters."),
            ));
        }
    }
    let isbn = match query.isbn.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(text) => Some(metadata::isbn::to_isbn13(text).ok_or_else(|| {
            ApiError::bad_request("invalid_isbn", "That is not a valid ISBN-10 or ISBN-13.")
        })?),
    };
    let matcher = state.matcher().ok_or_else(no_matcher)?;
    // Counted only for a search that is about to be made.
    state
        .search_limiter
        .take(user.id)
        .map_err(|wait| rate_limited("You searched too often.", wait))?;
    let found = match matcher.comic_target(id).await? {
        Some(target) => {
            matcher
                .search_comic(id, target, query.q.as_deref(), query.author.as_deref())
                .await
        }
        None => {
            matcher
                .search_with_isbn(
                    id,
                    query.q.as_deref(),
                    query.author.as_deref(),
                    isbn.as_deref(),
                )
                .await
        }
    }
    .map_err(matcher_error)?;
    Ok(Json(CandidateList {
        candidates: found
            .candidates
            .iter()
            .filter(|c| may_offer(&user.access, &c.candidate))
            .map(|c| CandidateInfo::new(id, f64::from(c.score), &c.candidate))
            .collect(),
        errors: if user.is_admin() {
            found.errors
        } else {
            let mut names = matcher.provider_names();
            names.push(anilist::NAME);
            without_details(found.errors, &names)
        },
    }))
}

fn rate_limited(what: &str, wait: u64) -> ApiError {
    ApiError::new(
        StatusCode::TOO_MANY_REQUESTS,
        "rate_limited",
        format!("{what} Try again in {wait} seconds."),
    )
    .with_retry_after(wait)
}

/// A provider's error can quote the start of its answer, which is for the admin (and the log).
/// Everyone else is told which provider is out: every line starts with `<provider>: `.
fn without_details(errors: Vec<String>, providers: &[&str]) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for error in errors {
        let provider = error
            .split_once(':')
            .map(|(name, _)| name)
            .filter(|name| providers.contains(name))
            .unwrap_or("metadata provider");
        let line = format!("{provider}: unavailable");
        if !lines.contains(&line) {
            lines.push(line);
        }
    }
    lines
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
/// from the stored ones or a recent search; the provider is asked for a fresh copy when it can be.
/// The library is shared, so this changes the book for everyone; who did it and when is recorded,
/// together with the change. Each user can apply 20 candidates in 5 minutes.
#[utoipa::path(
    post, path = "/api/v1/works/{id}/apply", operation_id = "apply_candidate", tag = "metadata",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Work id")),
    request_body = ApplyRequest,
    responses(
        (status = 200, description = "The work as it is now", body = WorkDetail),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such work (or you may not identify books), or the candidate is not known any more (`candidate_gone`: search again)", body = ErrorBody),
        (status = 409, description = "Online lookups are turned off for this library (`lookups_disabled`)", body = ErrorBody),
        (status = 429, description = "You applied too often (`rate_limited`); see `Retry-After`", body = ErrorBody),
        (status = 503, description = "Matching is not set up (`metadata_unavailable`)", body = ErrorBody),
    )
)]
pub(crate) async fn apply(
    State(state): State<AppState>,
    user: IdentifyUser,
    ApiPath(id): ApiPath<i64>,
    ApiJson(req): ApiJson<ApplyRequest>,
) -> Result<Json<WorkDetail>, ApiError> {
    access::require_work(&state, &user.access, id).await?;
    let matcher = state.matcher().ok_or_else(no_matcher)?;
    state
        .apply_limiter
        .take(user.id)
        .map_err(|wait| rate_limited("You applied results too often.", wait))?;
    let by = matcher::Identifier {
        user_id: user.id,
        username: user.username.clone(),
    };
    if let Some(target) = matcher.comic_target(id).await? {
        require_no_rating_lift(&state, &user.access, target).await?;
        let gone = || {
            matcher_error(matcher::Error::CandidateGone {
                provider: req.provider.clone(),
                external_id: req.external_id.clone(),
            })
        };
        if req.provider != anilist::NAME {
            return Err(gone());
        }
        // Not offered to them, so not theirs to apply.
        if user.access.has_age_limit()
            && matcher
                .comic_is_adult(target, &req.external_id)
                .await
                .map_err(matcher_error)?
        {
            return Err(gone());
        }
        // In a task of its own: a dropped connection cannot stop it between the volumes.
        let matcher = state.matcher_handle().ok_or_else(no_matcher)?;
        let external_id = req.external_id.clone();
        tokio::spawn(async move {
            matcher
                .apply_comic(id, target, &external_id, Some(by), unix_now())
                .await
        })
        .await
        .map_err(ApiError::internal)?
        .map_err(matcher_error)?;
        return Ok(Json(load_detail(&state.db, &user.access, id).await?));
    }
    // The record is written with the change, and a dropped connection stops neither.
    matcher
        .apply_for(id, &req.provider, &req.external_id, Some(by), unix_now())
        .await
        .map_err(matcher_error)?;
    // Its ASIN may bring chapters (ADR 0039).
    state.trigger_matching();
    // The new metadata may carry an age rating or nothing at all; what the user may see is
    // decided again here.
    Ok(Json(load_detail(&state.db, &user.access, id).await?))
}

/// Say that a work has no match: it needs no review any more and the background job leaves it alone
/// (a manual match or `POST /api/v1/works/{id}/match` still works).
#[utoipa::path(
    post, path = "/api/v1/works/{id}/no-match", operation_id = "mark_no_match", tag = "metadata",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Work id")),
    responses(
        (status = 204, description = "Marked"),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such work, or you may not identify books", body = ErrorBody),
    )
)]
pub(crate) async fn no_match(
    State(state): State<AppState>,
    user: IdentifyUser,
    ApiPath(id): ApiPath<i64>,
) -> Result<StatusCode, ApiError> {
    access::require_work(&state, &user.access, id).await?;
    tracing::info!(work_id = id, user_id = user.id, username = %user.username, "a book was marked as having no match");
    let now = unix_now();
    if let Some(matcher) = state.matcher()
        && let Some(target) = matcher.comic_target(id).await?
    {
        require_no_rating_lift(&state, &user.access, target).await?;
        matcher
            .no_match_comic(id, target, now)
            .await
            .map_err(matcher_error)?;
        return Ok(StatusCode::NO_CONTENT);
    }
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
/// candidates the server has stored or found in a recent search. Each user can have 300 covers
/// that are not cached fetched in 5 minutes.
#[utoipa::path(
    get, path = "/api/v1/candidates/cover", operation_id = "get_candidate_cover", tag = "metadata",
    security(("bearer" = []), ("cookie" = [])),
    params(CandidateCoverQuery),
    responses(
        (status = 200, description = "The image", content_type = "image/*", body = crate::files::Binary),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "No such work (or you may not identify books), or an unknown candidate, no cover or it cannot be fetched (`no_cover`)", body = ErrorBody),
        (status = 429, description = "Too many covers fetched (`rate_limited`); see `Retry-After`", body = ErrorBody),
        (status = 503, description = "Matching is not set up (`metadata_unavailable`)", body = ErrorBody),
    )
)]
pub(crate) async fn candidate_cover(
    State(state): State<AppState>,
    user: IdentifyUser,
    ApiQuery(query): ApiQuery<CandidateCoverQuery>,
) -> Result<Response, ApiError> {
    access::require_work(&state, &user.access, query.work_id).await?;
    let matcher = state.matcher().ok_or_else(no_matcher)?;
    let no_cover = || {
        ApiError::new(
            StatusCode::NOT_FOUND,
            "no_cover",
            "This candidate has no cover.",
        )
    };
    if user.access.has_age_limit()
        && query.provider == anilist::NAME
        && let Some(target) = matcher.comic_target(query.work_id).await?
        && matcher
            .comic_is_adult(target, &query.external_id)
            .await
            .map_err(|_| no_cover())?
    {
        return Err(no_cover());
    }
    let image = matcher
        .candidate_cover_admitted(query.work_id, &query.provider, &query.external_id, || {
            state.cover_limiter.take(user.id)
        })
        .await
        .map_err(|wait| rate_limited("Too many covers were fetched for you.", wait))?
        .ok_or_else(no_cover)?;
    let mut headers = HeaderMap::new();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(image.mime));
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=3600"),
    );
    Ok((headers, image.bytes).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_details_are_left_out_one_line_per_provider() {
        let errors = vec![
            "openlibrary: HTTP error 500: <html>internal".to_owned(),
            "openlibrary: rate limited, not asked again for 30 s".to_owned(),
            "googlebooks: not authorised (key abc)".to_owned(),
            "secret without a provider".to_owned(),
        ];
        assert_eq!(
            without_details(errors, &["openlibrary", "googlebooks"]),
            [
                "openlibrary: unavailable",
                "googlebooks: unavailable",
                "metadata provider: unavailable"
            ]
        );
    }
}
