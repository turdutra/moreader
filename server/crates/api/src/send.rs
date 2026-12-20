//! E-readers and "send to e-reader" (ADR 0014).
//!
//! - `GET/POST /api/v1/me/ereaders`, `DELETE /api/v1/me/ereaders/{id}`: the user's saved e-reader
//!   addresses (at most 10; a name and a valid address each).
//! - `POST /api/v1/files/{id}/send`: mail an EPUB, PDF, MOBI or AZW3 file to one of those
//!   addresses. See [`crate::mail`] for the rules (only saved addresses, access check, size cap,
//!   rate limit). 404 when the server has no SMTP settings.

use std::path::Path;
use std::str::FromStr;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use db::{ereaders, items, libraries};
use lettre::Address;
use lettre::message::header::ContentType;
use lettre::message::{Attachment, Mailbox, MultiPart, SinglePart};
use serde::{Deserialize, Serialize};
use tokio::io::AsyncReadExt;
use utoipa::ToSchema;

use crate::error::{ApiError, ApiJson, ApiPath, ErrorBody};
use crate::serve::{ResolveError, open_in_root};
use crate::session::AuthUser;
use crate::state::AppState;

/// A saved e-reader.
#[derive(Debug, Serialize, ToSchema)]
pub struct EreaderInfo {
    pub id: i64,
    /// What the user calls it, e.g. "Kindle Paperwhite".
    pub name: String,
    /// Its address, e.g. `someone_abc123@kindle.com`.
    pub email: String,
    pub created_at: i64,
}

impl From<ereaders::Ereader> for EreaderInfo {
    fn from(e: ereaders::Ereader) -> Self {
        Self {
            id: e.id,
            name: e.name,
            email: e.email,
            created_at: e.created_at,
        }
    }
}

/// Your saved e-readers, oldest first.
#[utoipa::path(
    get, path = "/api/v1/me/ereaders", operation_id = "list_ereaders", tag = "ereaders",
    security(("bearer" = []), ("cookie" = [])),
    responses(
        (status = 200, body = Vec<EreaderInfo>),
        (status = 401, description = "Not signed in", body = ErrorBody),
    )
)]
pub(crate) async fn list(
    State(state): State<AppState>,
    user: AuthUser,
) -> Result<Json<Vec<EreaderInfo>>, ApiError> {
    let rows = ereaders::list(&state.db, user.id).await?;
    Ok(Json(rows.into_iter().map(Into::into).collect()))
}

/// What `POST /api/v1/me/ereaders` takes.
#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateEreaderRequest {
    /// 1 to 100 characters.
    pub name: String,
    /// A mail address (at most 254 characters).
    pub email: String,
}

/// A mail address we are willing to send to: a plain `local@domain` (no display name, no angle
/// brackets, no comments), at most 254 characters, that `lettre` parses.
pub(crate) fn valid_email(email: &str) -> Option<String> {
    let email = email.trim();
    if email.len() > 254
        || email.len() < 3
        || email.chars().any(|c| {
            c.is_whitespace()
                || c.is_control()
                || matches!(c, '<' | '>' | '(' | ')' | ',' | ';' | '"')
        })
    {
        return None;
    }
    let address = Address::from_str(email).ok()?;
    // The domain needs a dot (`kindle.com`), so `user@localhost` typos are caught.
    address.domain().contains('.').then(|| address.to_string())
}

/// Save an e-reader address (at most 10; the same address twice is refused).
#[utoipa::path(
    post, path = "/api/v1/me/ereaders", operation_id = "create_ereader", tag = "ereaders",
    security(("bearer" = []), ("cookie" = [])),
    request_body = CreateEreaderRequest,
    responses(
        (status = 201, body = EreaderInfo),
        (status = 400, description = "Bad name or address, or you have 10 already (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 409, description = "You saved this address already (`conflict`)", body = ErrorBody),
    )
)]
pub(crate) async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    ApiJson(req): ApiJson<CreateEreaderRequest>,
) -> Result<(StatusCode, Json<EreaderInfo>), ApiError> {
    let name = req.name.trim();
    if name.is_empty() || name.chars().count() > 100 || name.chars().any(char::is_control) {
        return Err(ApiError::bad_request(
            "invalid_request",
            "The name must be 1 to 100 characters.",
        ));
    }
    let email = valid_email(&req.email).ok_or_else(|| {
        ApiError::bad_request("invalid_request", "That is not a valid e-mail address.")
    })?;
    let row = ereaders::add(&state.db, user.id, name, &email).await?;
    Ok((StatusCode::CREATED, Json(row.into())))
}

/// Forget an e-reader.
#[utoipa::path(
    delete, path = "/api/v1/me/ereaders/{id}", operation_id = "delete_ereader", tag = "ereaders",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "E-reader id")),
    responses(
        (status = 204, description = "Deleted"),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such e-reader of yours", body = ErrorBody),
    )
)]
pub(crate) async fn delete(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<i64>,
) -> Result<StatusCode, ApiError> {
    if ereaders::delete(&state.db, user.id, id).await? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::not_found("No such e-reader."))
    }
}

/// What `POST /api/v1/files/{id}/send` takes.
#[derive(Debug, Deserialize, ToSchema)]
pub struct SendRequest {
    /// One of your saved e-readers (`GET /api/v1/me/ereaders`). There is no other way to name a
    /// recipient.
    pub ereader_id: i64,
}

/// The answer of `POST /api/v1/files/{id}/send`.
#[derive(Debug, Serialize, ToSchema)]
pub struct SendResponse {
    /// The name of the e-reader the mail went to.
    pub sent_to: String,
}

/// The formats that can be mailed, with their MIME type.
fn mail_type(path: &str) -> Option<&'static str> {
    let ext = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)?;
    match ext.as_str() {
        "epub" => Some("application/epub+zip"),
        "pdf" => Some("application/pdf"),
        "mobi" => Some("application/x-mobipocket-ebook"),
        "azw3" => Some("application/vnd.amazon.ebook"),
        _ => None,
    }
}

/// A file name that is safe in a mail header: no path, no control characters or quotes.
fn safe_file_name(path: &str) -> String {
    let name = Path::new(path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("book");
    let clean: String = name
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '"' | '\\' | '/') {
                '_'
            } else {
                c
            }
        })
        .collect();
    clean.chars().take(120).collect()
}

fn no_send() -> ApiError {
    ApiError::new(
        StatusCode::NOT_FOUND,
        "send_disabled",
        "This server is not set up to send books by e-mail.",
    )
}

/// Mail a file to one of your e-readers (EPUB, PDF, MOBI or AZW3 only).
#[utoipa::path(
    post, path = "/api/v1/files/{id}/send", operation_id = "send_file_to_ereader", tag = "ereaders",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "File id (from `GET /api/v1/items/{id}/files`)")),
    request_body = SendRequest,
    responses(
        (status = 200, body = SendResponse),
        (status = 400, description = "Not an EPUB, PDF, MOBI or AZW3 (`unsupported_format`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such file or e-reader of yours, the file is not on disk (`file_missing`), or the server cannot send mail (`send_disabled`)", body = ErrorBody),
        (status = 413, description = "The file is bigger than `MOREADER_SEND_MAX_MB` (`too_large`)", body = ErrorBody),
        (status = 429, description = "You sent too many today (`rate_limited`); see `Retry-After`", body = ErrorBody),
        (status = 502, description = "The mail server refused it (`send_failed`)", body = ErrorBody),
    )
)]
pub(crate) async fn send(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(file_id): ApiPath<i64>,
    ApiJson(req): ApiJson<SendRequest>,
) -> Result<Json<SendResponse>, ApiError> {
    let mail = state.mail().ok_or_else(no_send)?;
    crate::access::require_file(&state, &user.access, file_id).await?;
    let ereader = ereaders::get(&state.db, user.id, req.ereader_id)
        .await?
        .ok_or_else(|| ApiError::not_found("No such e-reader."))?;
    let file = items::get_file(&state.db, file_id)
        .await?
        .ok_or_else(crate::access::no_such_file)?;
    let content_type = mail_type(&file.path).ok_or_else(|| {
        ApiError::bad_request(
            "unsupported_format",
            "Only EPUB, PDF, MOBI and AZW3 files can be sent to an e-reader.",
        )
    })?;
    let too_large = || {
        ApiError::new(
            StatusCode::PAYLOAD_TOO_LARGE,
            "too_large",
            format!(
                "This file is bigger than the {} MB this server sends by e-mail.",
                mail.max_bytes / (1024 * 1024)
            ),
        )
    };
    if u64::try_from(file.size).unwrap_or(u64::MAX) > mail.max_bytes {
        return Err(too_large());
    }
    let missing = || {
        ApiError::new(
            StatusCode::NOT_FOUND,
            "file_missing",
            "The file is not on disk (moved or deleted). Run a scan.",
        )
    };
    if file.missing_since.is_some() {
        return Err(missing());
    }
    let library = libraries::get(&state.db, file.library_id)
        .await?
        .ok_or_else(|| ApiError::internal("a file belongs to a library that does not exist"))?;
    let title = match items::get(&state.db, file.item_id).await? {
        Some(item) => db::works::get(&state.db, item.work_id)
            .await?
            .map(|w| w.work.title),
        None => None,
    };

    // The limit counts what passed every check above: a typo does not use it up.
    mail.limiter.take(user.id).map_err(|secs| {
        ApiError::new(
            StatusCode::TOO_MANY_REQUESTS,
            "rate_limited",
            format!(
                "You sent too many books by e-mail. Try again in {} minutes.",
                secs.div_ceil(60)
            ),
        )
        .with_retry_after(secs)
    })?;

    let _slot = mail.gate.acquire().await.map_err(ApiError::internal)?;
    let opened = open_in_root(Path::new(&library.root), &file.path)
        .await
        .map_err(|e| match e {
            ResolveError::Missing => missing(),
            other => other.into(),
        })?;
    // Read at most one byte past the limit: the file may have grown since the scan.
    let mut bytes = Vec::new();
    opened
        .take(mail.max_bytes + 1)
        .read_to_end(&mut bytes)
        .await
        .map_err(ApiError::internal)?;
    if bytes.len() as u64 > mail.max_bytes {
        return Err(too_large());
    }

    let to: Mailbox = format!("{} <{}>", mailbox_name(&ereader.name), ereader.email)
        .parse()
        .or_else(|_| ereader.email.parse())
        .map_err(|e| ApiError::internal(format!("a saved address does not parse: {e}")))?;
    let name = safe_file_name(&file.path);
    let subject = title
        .map(|t| {
            t.chars()
                .filter(|c| !c.is_control())
                .take(100)
                .collect::<String>()
        })
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| name.clone());
    let attachment = Attachment::new(name.clone()).body(
        bytes,
        ContentType::parse(content_type).map_err(ApiError::internal)?,
    );
    let message = lettre::Message::builder()
        .from(mail.from.clone())
        .to(to)
        .subject(subject)
        .multipart(
            MultiPart::mixed()
                .singlepart(SinglePart::plain(format!("{name}\n\nSent from moreader.")))
                .singlepart(attachment),
        )
        .map_err(ApiError::internal)?;
    mail.mailer.send(message).await.map_err(|e| {
        tracing::warn!(error = %e, "cannot send a book by e-mail");
        ApiError::new(
            StatusCode::BAD_GATEWAY,
            "send_failed",
            "The mail server did not accept the message. Ask the admin to check the SMTP settings.",
        )
    })?;
    Ok(Json(SendResponse {
        sent_to: ereader.name,
    }))
}

/// A display name that is safe in a header: no quotes, brackets or control characters.
fn mailbox_name(name: &str) -> String {
    name.chars()
        .filter(|c| !c.is_control() && !matches!(c, '"' | '<' | '>' | '\\' | ',' | ';'))
        .collect::<String>()
        .trim()
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_checked() {
        assert_eq!(
            valid_email(" me_x1@kindle.com ").as_deref(),
            Some("me_x1@kindle.com")
        );
        for bad in [
            "",
            "a",
            "a@b",
            "a@localhost",
            "a b@c.com",
            "<a@b.com>",
            "Bob <a@b.com>",
            "a@b.com, c@d.com",
            "a@b.com\r\nBcc: x@y.com",
            "\"a b\"@c.com",
            "a@@c.com",
            "@c.com",
            "a@.com",
        ] {
            assert!(valid_email(bad).is_none(), "{bad:?}");
        }
    }

    #[test]
    fn only_mailable_formats() {
        assert_eq!(mail_type("A/b.EPUB"), Some("application/epub+zip"));
        assert!(
            mail_type("b.pdf").is_some()
                && mail_type("b.mobi").is_some()
                && mail_type("b.azw3").is_some()
        );
        for no in ["b.cbz", "b.mp3", "b.fb2", "b.zip", "b", "b.epub.exe"] {
            assert!(mail_type(no).is_none(), "{no}");
        }
    }

    #[test]
    fn file_and_display_names_are_cleaned() {
        assert_eq!(safe_file_name("x/y/Dune \"1\".epub"), "Dune _1_.epub");
        assert_eq!(mailbox_name("My \"Kindle\" <x>"), "My Kindle x");
    }
}
