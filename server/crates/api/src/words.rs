//! The words a reader looked up (ADR 0039 slice 7): `/api/v1/me/words`. Private, like reviews:
//! only your own, no route takes a user id, and admins see nobody else's.

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use db::words::{self, NewWord, Saved, Word};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::{IntoParams, ToSchema};

use crate::error::{ApiError, ApiJson, ApiPath, ApiQuery, ErrorBody};
use crate::serve::content_disposition;
use crate::session::AuthUser;
use crate::state::{AppState, unix_now};

const DEFAULT_LIMIT: i64 = 100;
const MAX_LIMIT: i64 = 500;
const MAX_WORD_CHARS: usize = 200;
const MAX_SENTENCE_CHARS: usize = 1000;
const MAX_LANGUAGE_CHARS: usize = 35;
const MAX_LOCATOR_BYTES: usize = 16 * 1024;

/// A word you looked up.
#[derive(Debug, Serialize, ToSchema)]
pub struct WordInfo {
    /// A UUID.
    pub id: String,
    pub word: String,
    /// A language tag (`en`, `pt-BR`).
    pub language: String,
    /// The sentence it stood in, when known.
    pub sentence: Option<String>,
    pub known: bool,
    /// How many times it was looked up.
    pub count: i64,
    /// The book it was looked up in, while you may see it. `work_title` stays when the book goes.
    pub work_id: Option<i64>,
    pub work_title: Option<String>,
    pub item_id: Option<i64>,
    /// The place in the item (a Readium Locator), with `item_id`.
    #[schema(value_type = Option<Object>)]
    pub locator: Option<Value>,
    pub created_at: i64,
    pub updated_at: i64,
}

impl From<Word> for WordInfo {
    fn from(w: Word) -> Self {
        Self {
            locator: w
                .locator_json
                .as_deref()
                .and_then(|l| serde_json::from_str(l).ok()),
            id: w.id,
            word: w.word,
            language: w.language,
            sentence: w.sentence,
            known: w.known,
            count: w.count,
            work_id: w.work_id,
            work_title: w.work_title,
            item_id: w.item_id,
            created_at: w.created_at,
            updated_at: w.updated_at,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct WordPage {
    /// How many words match, on all pages.
    pub total: i64,
    pub limit: i64,
    pub offset: i64,
    pub items: Vec<WordInfo>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct WordQuery {
    /// Text to find in the word, its sentence or the book's title.
    pub q: Option<String>,
    /// Only the words marked as known, or only the others.
    pub known: Option<bool>,
    /// 1 to 500, default 100.
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateWordRequest {
    /// A UUID made by the client, so that a repeated upload counts once; the server makes one when
    /// it is left out.
    #[serde(default)]
    pub id: Option<String>,
    /// At most 200 characters.
    pub word: String,
    /// A language tag (`en`, `pt-BR`); `und` when the book does not say.
    pub language: String,
    /// At most 1,000 characters.
    #[serde(default)]
    pub sentence: Option<String>,
    #[serde(default)]
    pub item_id: Option<i64>,
    /// The place in the item; ignored without `item_id`.
    #[serde(default)]
    #[schema(value_type = Option<Object>)]
    pub locator: Option<Value>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateWordRequest {
    pub known: bool,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ExportQuery {
    /// `csv` or `anki` (tab separated text that Anki imports).
    pub format: String,
}

fn invalid(message: &str) -> ApiError {
    ApiError::bad_request("invalid_request", message)
}

/// Text on one line with single spaces and no control characters.
fn one_line(text: &str) -> String {
    text.split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn valid_language(tag: &str) -> bool {
    tag.len() <= MAX_LANGUAGE_CHARS
        && tag.split('-').enumerate().all(|(i, part)| {
            if i == 0 {
                (2..=8).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_alphabetic())
            } else {
                (1..=8).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_alphanumeric())
            }
        })
}

/// A UUID in its usual 36 characters, lower case.
fn uuid(id: &str) -> Option<String> {
    let ok = id.len() == 36
        && id.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        });
    ok.then(|| id.to_ascii_lowercase())
}

fn new_uuid() -> String {
    let mut b: [u8; 16] = rand::random();
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let hex: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

fn no_such_word() -> ApiError {
    ApiError::not_found("No such word.")
}

/// Your words, the latest look-up first.
#[utoipa::path(
    get, path = "/api/v1/me/words", operation_id = "list_my_words", tag = "words",
    security(("bearer" = []), ("cookie" = [])),
    params(WordQuery),
    responses(
        (status = 200, body = WordPage),
        (status = 400, description = "A bad `limit`, `offset` or `q` (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
    )
)]
pub(crate) async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    ApiQuery(query): ApiQuery<WordQuery>,
) -> Result<Json<WordPage>, ApiError> {
    let limit = query.limit.unwrap_or(DEFAULT_LIMIT);
    let offset = query.offset.unwrap_or(0);
    if limit < 1 || offset < 0 {
        return Err(invalid("limit must be positive and offset 0 or more."));
    }
    if query
        .q
        .as_deref()
        .is_some_and(|q| q.chars().count() > MAX_WORD_CHARS)
    {
        return Err(invalid("The search can be at most 200 characters long."));
    }
    let limit = limit.min(MAX_LIMIT);
    let (total, rows) = words::list(
        &state.db,
        &user.access,
        query.q.as_deref(),
        query.known,
        limit,
        offset,
    )
    .await?;
    Ok(Json(WordPage {
        total,
        limit,
        offset,
        items: rows.into_iter().map(Into::into).collect(),
    }))
}

/// Keep a word you looked up. A word you have in that language already (compared without case) is
/// counted again and takes the newest sentence and place.
#[utoipa::path(
    post, path = "/api/v1/me/words", operation_id = "save_my_word", tag = "words",
    security(("bearer" = []), ("cookie" = [])),
    request_body = CreateWordRequest,
    responses(
        (status = 201, body = WordInfo),
        (status = 200, description = "You had it (or this `id` was sent before)", body = WordInfo),
        (status = 400, description = "An empty or too long word or sentence, or a bad language, id or locator (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such item", body = ErrorBody),
        (status = 409, description = "You keep 20,000 words already (`too_many_words`)", body = ErrorBody),
    )
)]
pub(crate) async fn save(
    State(state): State<AppState>,
    user: AuthUser,
    ApiJson(body): ApiJson<CreateWordRequest>,
) -> Result<Response, ApiError> {
    let word = one_line(&body.word);
    if word.is_empty() || word.chars().count() > MAX_WORD_CHARS {
        return Err(invalid("The word must have 1 to 200 characters."));
    }
    if !valid_language(&body.language) {
        return Err(invalid(
            "A language is given by its tag, such as en or pt-BR.",
        ));
    }
    let sentence = body
        .sentence
        .as_deref()
        .map(one_line)
        .filter(|s| !s.is_empty());
    if sentence
        .as_ref()
        .is_some_and(|s| s.chars().count() > MAX_SENTENCE_CHARS)
    {
        return Err(invalid("The sentence can be at most 1000 characters long."));
    }
    let id = match &body.id {
        Some(id) => uuid(id).ok_or_else(|| invalid("The id must be a UUID."))?,
        None => new_uuid(),
    };
    let locator = match (body.item_id, &body.locator) {
        (Some(_), Some(locator)) => {
            let text = locator.to_string();
            if !locator.is_object() || text.len() > MAX_LOCATOR_BYTES {
                return Err(invalid("The locator must be an object of at most 16 KiB."));
            }
            Some(text)
        }
        _ => None,
    };
    if let Some(item) = body.item_id {
        crate::access::require_item(&state, &user.access, item).await?;
    }
    let new = NewWord {
        id: &id,
        word_key: &domain::words::word_key(&word),
        word: &word,
        lang_key: &domain::words::language_key(&body.language),
        language: &body.language,
        sentence: sentence.as_deref(),
        item_id: body.item_id,
        locator_json: locator.as_deref(),
    };
    match words::save(&state.db, &user.access, &new, unix_now()).await? {
        Saved::Created(w) => Ok((StatusCode::CREATED, Json(WordInfo::from(*w))).into_response()),
        Saved::Existing(w) => Ok(Json(WordInfo::from(*w)).into_response()),
        Saved::Full => Err(ApiError::conflict(
            "too_many_words",
            "You keep 20,000 words already. Delete some first.",
        )),
    }
}

/// Mark a word as known or not.
#[utoipa::path(
    patch, path = "/api/v1/me/words/{id}", operation_id = "update_my_word", tag = "words",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = String, Path, description = "Word id")),
    request_body = UpdateWordRequest,
    responses(
        (status = 200, body = WordInfo),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such word", body = ErrorBody),
    )
)]
pub(crate) async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<String>,
    ApiJson(body): ApiJson<UpdateWordRequest>,
) -> Result<Json<WordInfo>, ApiError> {
    let id = uuid(&id).ok_or_else(no_such_word)?;
    if !words::set_known(&state.db, user.id, &id, body.known, unix_now()).await? {
        return Err(no_such_word());
    }
    let word = words::get(&state.db, &user.access, &id)
        .await?
        .ok_or_else(no_such_word)?;
    Ok(Json(word.into()))
}

/// Delete a word.
#[utoipa::path(
    delete, path = "/api/v1/me/words/{id}", operation_id = "delete_my_word", tag = "words",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = String, Path, description = "Word id")),
    responses(
        (status = 204, description = "Deleted"),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such word", body = ErrorBody),
    )
)]
pub(crate) async fn delete(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<String>,
) -> Result<StatusCode, ApiError> {
    let id = uuid(&id).ok_or_else(no_such_word)?;
    if words::delete(&state.db, user.id, &id).await? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(no_such_word())
    }
}

/// All your words as a file: CSV for a spreadsheet, or text for Anki.
#[utoipa::path(
    get, path = "/api/v1/me/words/export", operation_id = "export_my_words", tag = "words",
    security(("bearer" = []), ("cookie" = [])),
    params(ExportQuery),
    responses(
        (status = 200, description = "An attachment", body = String, content_type = "text/csv"),
        (status = 400, description = "An unknown format (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
    )
)]
pub(crate) async fn export(
    State(state): State<AppState>,
    user: AuthUser,
    ApiQuery(query): ApiQuery<ExportQuery>,
) -> Result<Response, ApiError> {
    let anki = match query.format.as_str() {
        "csv" => false,
        "anki" => true,
        _ => return Err(invalid("The format is csv or anki.")),
    };
    let (_, rows) = words::list(&state.db, &user.access, None, None, words::MAX_WORDS, 0).await?;
    let (body, mime, name) = if anki {
        (
            anki_text(&rows),
            "text/plain; charset=utf-8",
            "moreader-words-anki.txt",
        )
    } else {
        (csv(&rows), "text/csv; charset=utf-8", "moreader-words.csv")
    };
    let mut response = body.into_response();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
    headers.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&content_disposition(true, name)).map_err(ApiError::internal)?,
    );
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-store"),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    Ok(response)
}

/// One CSV field, quoted. A spreadsheet takes a cell that starts with one of these for a formula,
/// so it gets a `'` first, which spreadsheets do not show.
fn csv_field(value: &str) -> String {
    let guard = if value.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        "'"
    } else {
        ""
    };
    format!("\"{guard}{}\"", value.replace('"', "\"\""))
}

fn csv(rows: &[Word]) -> String {
    // The byte order mark makes Excel read the file as UTF-8.
    let mut out = String::from("\u{FEFF}word,language,sentence,book,known,count,looked_up\r\n");
    for w in rows {
        let fields = [
            w.word.as_str(),
            &w.language,
            w.sentence.as_deref().unwrap_or_default(),
            w.work_title.as_deref().unwrap_or_default(),
            if w.known { "yes" } else { "no" },
            &w.count.to_string(),
            &db::dates::date_of_unix(w.created_at),
        ]
        .map(csv_field);
        out.push_str(&fields.join(","));
        out.push_str("\r\n");
    }
    out
}

/// A field of Anki's tab separated text: one line, quoted when it would read as something else.
fn anki_field(value: &str) -> String {
    let line = one_line(value);
    if line.starts_with('#') || line.contains('"') {
        format!("\"{}\"", line.replace('"', "\"\""))
    } else {
        line
    }
}

fn anki_text(rows: &[Word]) -> String {
    let mut out =
        String::from("#separator:tab\n#html:false\n#columns:Word\tSentence\tBook\tLanguage\n");
    for w in rows {
        let fields = [
            w.word.as_str(),
            w.sentence.as_deref().unwrap_or_default(),
            w.work_title.as_deref().unwrap_or_default(),
            &w.language,
        ]
        .map(anki_field);
        out.push_str(&fields.join("\t"));
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str, sentence: &str) -> Word {
        Word {
            id: new_uuid(),
            word: text.into(),
            language: "en".into(),
            sentence: Some(sentence.into()),
            known: false,
            count: 2,
            work_id: None,
            work_title: Some("Dune".into()),
            item_id: None,
            locator_json: None,
            created_at: 0,
            updated_at: 0,
        }
    }

    #[test]
    fn a_cell_cannot_start_a_formula() {
        let text = csv(&[word("=HYPERLINK(\"x\")", "-2+3, \"so\"\nit goes")]);
        assert!(text.contains("\"'=HYPERLINK(\"\"x\"\")\""), "{text}");
        assert!(text.contains("\"'-2+3, \"\"so\"\"\nit goes\""), "{text}");
        for first in ["+", "@", "\t", "\r"] {
            assert!(csv_field(&format!("{first}x")).starts_with("\"'"));
        }
        assert_eq!(csv_field("plain"), "\"plain\"");
    }

    #[test]
    fn anki_lines_have_four_fields() {
        let text = anki_text(&[word("#tag", "a\tb\nc \"d\"")]);
        let line = text.lines().nth(3).unwrap();
        assert_eq!(line, "\"#tag\"\t\"a b c \"\"d\"\"\"\tDune\ten");
    }

    #[test]
    fn ids_and_languages_are_checked() {
        let id = new_uuid();
        assert_eq!(uuid(&id.to_uppercase()), Some(id));
        assert_eq!(uuid("../../etc/passwd"), None);
        for good in ["en", "pt-BR", "zh-Hant-TW", "und"] {
            assert!(valid_language(good), "{good}");
        }
        for bad in ["", "e", "en_US", "en-", "<x>"] {
            assert!(!valid_language(bad), "{bad}");
        }
    }
}
