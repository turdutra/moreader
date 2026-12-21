//! The offline dictionaries (ADR 0020): what is installed, the whole file for the Android app, and
//! looking a selection up for the web reader. The files are built by `moreader dict build` into
//! `<config>/dictionaries/` (the `dictionary` crate). They hold no library data, so every signed-in
//! user may use them.

use std::path::PathBuf;

use axum::Json;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::response::Response;
use dictionary::{Dictionary, Query, QueryError};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::error::{ApiError, ApiPath, ApiQuery, ErrorBody};
use crate::files::Binary;
use crate::serve::{ServeOptions, content_disposition, serve_file};
use crate::session::AuthUser;
use crate::state::AppState;

/// An installed dictionary.
#[derive(Debug, Serialize, ToSchema)]
pub struct DictionaryInfo {
    /// The language of its words (`en`).
    pub lang: String,
    /// Size of the file in bytes.
    pub size: u64,
    pub entries: u64,
    /// Inflected forms.
    pub forms: u64,
    /// Entries of two or more words.
    pub phrases: u64,
    /// Entries with translations (once per language).
    pub translations: u64,
    /// The languages it has translations into.
    pub targets: Vec<String>,
    /// Unix seconds.
    pub built_at: i64,
    pub source: String,
    pub license: String,
    /// The credit to show with its text.
    pub attribution: String,
}

impl From<dictionary::Info> for DictionaryInfo {
    fn from(i: dictionary::Info) -> Self {
        Self {
            lang: i.lang,
            size: i.size,
            entries: i.entries,
            forms: i.forms,
            phrases: i.phrases,
            translations: i.translations,
            targets: i.targets,
            built_at: i.built_at,
            source: i.source,
            license: i.license,
            attribution: i.attribution,
        }
    }
}

/// A meaning.
#[derive(Debug, Serialize, ToSchema)]
pub struct DictionarySense {
    /// From the general to the specific meaning; usually one.
    pub glosses: Vec<String>,
    /// Up to two.
    pub examples: Vec<String>,
}

/// A headword with one part of speech.
#[derive(Debug, Serialize, ToSchema)]
pub struct DictionaryEntry {
    pub word: String,
    /// Part of speech (`noun`, `verb`, `adj`, ...).
    pub pos: String,
    pub senses: Vec<DictionarySense>,
    /// In the `target` language; empty without one, or when the dictionary has none.
    pub translations: Vec<String>,
}

impl From<dictionary::Entry> for DictionaryEntry {
    fn from(e: dictionary::Entry) -> Self {
        Self {
            word: e.word,
            pos: e.pos,
            senses: e
                .senses
                .into_iter()
                .map(|s| DictionarySense {
                    glosses: s.glosses,
                    examples: s.examples,
                })
                .collect(),
            translations: e.translations,
        }
    }
}

/// The entries of one word of the selection.
#[derive(Debug, Serialize, ToSchema)]
pub struct WordLookup {
    /// The word as selected, without the punctuation around it.
    pub word: String,
    /// Empty: not in the dictionary.
    pub entries: Vec<DictionaryEntry>,
}

/// What a dictionary says about a selection.
#[derive(Debug, Serialize, ToSchema)]
pub struct LookupResponse {
    pub lang: String,
    /// The selection as looked up (punctuation around the words removed).
    pub query: String,
    pub target: Option<String>,
    /// Entries of the whole selection: a word, or an expression ("kicked the bucket" gives "kick
    /// the bucket"). Empty: the selection has no entry of its own.
    pub phrase: Vec<DictionaryEntry>,
    /// Each word on its own, for a selection of two or more words; else empty.
    pub words: Vec<WordLookup>,
    pub license: String,
    pub attribution: String,
}

fn folder(state: &AppState) -> PathBuf {
    state.config_dir().join(dictionary::DIR)
}

fn no_such() -> ApiError {
    ApiError::not_found("No dictionary for this language.")
}

/// The dictionary file of `lang`, if it is there.
async fn installed_file(state: &AppState, lang: &str) -> Result<PathBuf, ApiError> {
    let path = dictionary::file(&folder(state), lang).ok_or_else(no_such)?;
    match tokio::fs::metadata(&path).await {
        Ok(m) if m.is_file() => Ok(path),
        Ok(_) => Err(no_such()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(no_such()),
        Err(e) => Err(ApiError::internal(e)),
    }
}

/// The installed dictionaries.
#[utoipa::path(
    get, path = "/api/v1/dictionaries", operation_id = "list_dictionaries", tag = "dictionaries",
    security(("bearer" = []), ("cookie" = [])),
    responses(
        (status = 200, body = Vec<DictionaryInfo>),
        (status = 401, description = "Not signed in", body = ErrorBody),
    )
)]
pub(crate) async fn list(
    State(state): State<AppState>,
    _user: AuthUser,
) -> Result<Json<Vec<DictionaryInfo>>, ApiError> {
    let all = dictionary::installed(&folder(&state))
        .await
        .map_err(ApiError::internal)?;
    Ok(Json(all.into_iter().map(Into::into).collect()))
}

/// The whole dictionary, an SQLite database (the schema is in ADR 0020), for offline use. It has
/// an `ETag`: send `If-None-Match` to fetch it again only after it was rebuilt.
#[utoipa::path(
    get, path = "/api/v1/dictionaries/{lang}/file", operation_id = "download_dictionary", tag = "dictionaries",
    security(("bearer" = []), ("cookie" = [])),
    params(("lang" = String, Path, description = "Language code")),
    responses(
        (status = 200, description = "The database", content_type = "application/vnd.sqlite3", body = Binary),
        (status = 304, description = "Unchanged since `If-None-Match`"),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "No dictionary for this language", body = ErrorBody),
    )
)]
pub(crate) async fn file(
    State(state): State<AppState>,
    _user: AuthUser,
    ApiPath(lang): ApiPath<String>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let path = installed_file(&state, &lang).await?;
    let file = tokio::fs::File::open(&path)
        .await
        .map_err(ApiError::internal)?;
    let options = ServeOptions {
        content_type: "application/vnd.sqlite3",
        disposition: Some(content_disposition(true, &format!("{lang}.sqlite"))),
        cache_control: "private, no-cache",
    };
    serve_file(file, &headers, &options).await
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct LookupQuery {
    /// The selection: at most 200 characters and 12 words.
    q: String,
    /// Also give translations into this language (`pt`).
    target: Option<String>,
}

/// Look a selection up: as an expression first, then word by word.
#[utoipa::path(
    get, path = "/api/v1/dictionaries/{lang}/lookup", operation_id = "lookup_dictionary", tag = "dictionaries",
    security(("bearer" = []), ("cookie" = [])),
    params(("lang" = String, Path, description = "Language of the selection"), LookupQuery),
    responses(
        (status = 200, body = LookupResponse),
        (status = 400, description = "Empty or too long `q`, or a bad `target` (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "No dictionary for this language", body = ErrorBody),
        (status = 503, description = "Busy (`server_busy`)", body = ErrorBody),
    )
)]
pub(crate) async fn lookup(
    State(state): State<AppState>,
    _user: AuthUser,
    ApiPath(lang): ApiPath<String>,
    ApiQuery(request): ApiQuery<LookupQuery>,
) -> Result<Json<LookupResponse>, ApiError> {
    let invalid = |message: String| ApiError::bad_request("invalid_request", message);
    let query = Query::parse(&request.q).map_err(|e: QueryError| invalid(e.to_string()))?;
    let target = request.target.filter(|t| !t.is_empty());
    if target
        .as_deref()
        .is_some_and(|t| !dictionary::valid_lang(t))
    {
        return Err(invalid("target must be a language code (\"pt\").".into()));
    }
    let path = installed_file(&state, &lang).await?;
    let _slot = state.dictionary_slot().await?;
    let mut dictionary = Dictionary::open(&path).await.map_err(ApiError::internal)?;
    let found = dictionary
        .lookup(&query, target.as_deref())
        .await
        .map_err(ApiError::internal)?;
    dictionary.close().await.map_err(ApiError::internal)?;
    Ok(Json(LookupResponse {
        lang,
        query: query.shown(),
        target,
        phrase: found.phrase.into_iter().map(Into::into).collect(),
        words: found
            .words
            .into_iter()
            .map(|w| WordLookup {
                word: w.word,
                entries: w.entries.into_iter().map(Into::into).collect(),
            })
            .collect(),
        license: dictionary::LICENSE.to_owned(),
        attribution: dictionary::ATTRIBUTION.to_owned(),
    }))
}
