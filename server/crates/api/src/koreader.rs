//! KOReader sync, the `kosync` protocol of KOReader's "Progress sync" plugin, under `/koreader`.
//!
//! Point KOReader's custom sync server at `http://<server>/koreader`. The plugin then calls
//! (paths relative to that URL, see `plugins/kosync.koplugin/api.json` in KOReader):
//!
//! | call | |
//! |---|---|
//! | `POST/PUT /users/create` | refused (403): accounts are made in moreader, the user creates an app password |
//! | `GET /users/auth` | 200 `{"authorized":"OK"}` or 401 |
//! | `PUT /syncs/progress` | store `{document, progress, percentage, device, device_id}` |
//! | `GET /syncs/progress/{document}` | the stored position, or `{}` if there is none |
//!
//! Every call except `create` carries `x-auth-user` (the moreader username) and `x-auth-key`
//! (what KOReader derives from the password the user typed: its MD5, in lowercase hex). The user
//! types an app password with purpose `kosync` or `any`; see [`crate::appauth`].
//!
//! Positions are stored per user and per *document*, KOReader's name for a book: a hash of the
//! file. KOReader's default is the "binary" method, the partial MD5 of the file ([`partial_md5`]);
//! its "filename" method (MD5 of the file name) is stored too but cannot be linked to a file.
//! For the binary hash, the files of the library get a `koreader_md5` lazily
//! ([`hash_new_files`]) so that [`list_progress`] can tell which book a position belongs to.
//!
//! # Link to the web reader's progress (ADR 0011, amendments)
//! When the document is one of our EPUB or PDF files, a push also writes the user's `progress` row
//! of that item (`updated_at` = now, the locator holds KOReader's own position in a `koreader`
//! field), through the same last-write-wins rule as `PUT /items/{id}/progress`; a row that is
//! somehow newer is left alone. For an EPUB whose pointer is found in the book
//! ([`crate::places`]), the locator is a place (`href`, `progression`, `totalProgression`, the words
//! around it) and `percent` is counted as the web reader does; otherwise it is KOReader's
//! percentage.
//!
//! KOReader pushes whenever a book is closed and cannot ask its reader, so a push never moves the
//! place backwards that the web, the app or another KOReader device wrote further on: it is only
//! stored as KOReader's own ([`progress::put_from_koreader`]). "Further on" is told by the place in
//! the book when both are known, else by percent. The device that wrote the row may go back, and a
//! finished book follows KOReader again once the reader has moved there.
//!
//! KOReader's `GET` handling (`plugins/kosync.koplugin/main.lua`): it needs `percentage` (without it
//! it says "No progress found"), ignores an answer that is from itself or equals its own
//! `percentage` or `progress`, shows `percentage` and `device` in its prompt, decides who is newer
//! from `timestamp`, and jumps with `progress` only: `GotoPage(tonumber(progress))` for PDF-like
//! documents and `GotoXPointer(progress)` for reflowable ones. A percentage alone cannot be applied.
//! So when the position of the web or the app is newer than KOReader's (or was kept because it is
//! further on), it is answered as `progress`: the page of a PDF, a pointer for an EPUB. When no
//! pointer can be made, KOReader gets its own stored position back. After a jump KOReader pushes the
//! pointer it was sent; that push is recognised and leaves the web's row as it is.
//!
//! These routes are not part of `openapi.json` (a protocol of its own, not the REST API); the
//! mapping route `GET /api/v1/koreader/progress` is.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use db::app_passwords::Purpose;
use db::progress::{self, Compared, FINISHED_PERCENT, KoreaderPush, NewProgress};
use db::{ItemKind, devices, kosync, libraries};
use domain::xpointer::same_pointer;
use md5::{Digest, Md5};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use utoipa::ToSchema;

use crate::appauth::{self, AppUser, Proof, hex};
use crate::auth::ClientIp;
use crate::error::{ApiError, ApiJson, ApiPath, ErrorBody};
use crate::places::{self, Survey};
use crate::serve::open_in_root;
use crate::session::AuthUser;
use crate::state::{AppState, unix_now};

const MAX_DOCUMENT_CHARS: usize = 256;
const MAX_PROGRESS_CHARS: usize = 4096;
const MAX_DEVICE_CHARS: usize = 200;
/// Files whose hashes are written together.
const HASH_BATCH: i64 = 300;
/// How long a request waits for the hashes of new files.
const HASH_WAIT: Duration = Duration::from_secs(3);

/// KOReader's partial MD5 of a file (`util.partialMD5` in KOReader's `frontend/util.lua`):
/// the MD5 of up to 1024 bytes read at each of the offsets 0, 1024, 4096, 16384, ... (1024 shifted
/// left by 2*i for i = 0..=10, after one more at offset 0 for i = -1, whose shift count wraps to 30
/// and gives 2^40 mod 2^32 = 0), stopping at the first offset past the end of the file. Lowercase hex.
///
/// Blocking: call it from a blocking task.
pub fn partial_md5(path: &Path) -> std::io::Result<String> {
    partial_md5_of(std::fs::File::open(path)?)
}

/// [`partial_md5`] of a file that is already open (so the server hashes exactly the file it
/// checked with `open_in_root`). Blocking.
fn partial_md5_of(mut file: std::fs::File) -> std::io::Result<String> {
    let mut md5 = Md5::new();
    let mut buf = [0u8; 1024];
    for i in -1i32..=10 {
        let offset: u64 = if i < 0 { 0 } else { 1024u64 << (2 * i) };
        file.seek(SeekFrom::Start(offset))?;
        let mut filled = 0;
        while filled < buf.len() {
            let n = file.read(&mut buf[filled..])?;
            if n == 0 {
                break;
            }
            filled += n;
        }
        if filled == 0 {
            break; // `file:read` returns nil at the end of the file
        }
        md5.update(&buf[..filled]);
    }
    Ok(hex(&md5.finalize()))
}

/// Compute the KOReader hash of the files that have none. One that cannot be read now (it is gone, its
/// library is not mounted, permissions) is left for the next time, and does not hold up the others.
async fn hash_files(state: &AppState) -> Result<(), ApiError> {
    let mut roots: HashMap<i64, Option<String>> = HashMap::new();
    let mut after = 0;
    loop {
        let files = kosync::files_to_hash(&state.db, after, HASH_BATCH).await?;
        let Some(last) = files.last() else {
            return Ok(());
        };
        after = last.id;
        let mut hashes = Vec::new();
        for file in files {
            if let Entry::Vacant(slot) = roots.entry(file.library_id) {
                let library = libraries::get(&state.db, file.library_id).await?;
                // Not mounted: no use in asking for each of its files.
                slot.insert(
                    library
                        .map(|l| l.root)
                        .filter(|root| Path::new(root).is_dir()),
                );
            }
            let Some(Some(root)) = roots.get(&file.library_id) else {
                continue;
            };
            let opened = match open_in_root(Path::new(root), &file.path).await {
                Ok(opened) => opened.into_std().await,
                Err(crate::serve::ResolveError::Io(e)) => {
                    tracing::debug!(file_id = file.id, error = %e, "cannot hash a file for KOReader");
                    continue;
                }
                Err(_) => continue,
            };
            match tokio::task::spawn_blocking(move || partial_md5_of(opened)).await {
                Ok(Ok(md5)) => hashes.push((file.id, md5)),
                Ok(Err(e)) => {
                    tracing::debug!(file_id = file.id, error = %e, "cannot hash a file for KOReader");
                }
                Err(e) => return Err(ApiError::internal(e)),
            }
        }
        kosync::set_file_md5s(&state.db, &hashes).await?;
    }
}

/// [`hash_files`] in a task of its own, one at a time on the whole server. The caller waits for it,
/// but not for long: after the first scan of a large library it has a lot to read, and what it finds
/// then links from the next sync on.
async fn hash_new_files(state: &AppState) {
    let Ok(turn) = Arc::clone(&state.koreader_hashing).try_acquire_owned() else {
        return; // somebody else's request has started it
    };
    let work = {
        let state = state.clone();
        tokio::spawn(async move {
            let _turn = turn;
            if let Err(e) = hash_files(&state).await {
                tracing::warn!(error = %e.message(), "cannot hash the files for KOReader");
            }
        })
    };
    let _ = tokio::time::timeout(HASH_WAIT, work).await;
}

/// `x-auth-user` and `x-auth-key` -> the user, through the rate limiter.
async fn sync_user(state: &AppState, ip: &str, headers: &HeaderMap) -> Result<AppUser, ApiError> {
    let get = |name: &str| headers.get(name).and_then(|v| v.to_str().ok());
    let (Some(user), Some(key)) = (get("x-auth-user"), get("x-auth-key")) else {
        return Err(ApiError::unauthorized_basic());
    };
    appauth::authenticate(state, ip, user, Proof::KosyncKey(key), Purpose::Kosync).await
}

fn json_response(status: StatusCode, body: Value) -> (StatusCode, Json<Value>) {
    (status, Json(body))
}

/// `POST/PUT /koreader/users/create`: KOReader's "Register" button. Refused with a pointer to the
/// app passwords.
pub(crate) async fn create_user() -> (StatusCode, Json<Value>) {
    json_response(
        StatusCode::FORBIDDEN,
        json!({
            "message": "moreader does not create accounts here. In moreader open Settings > Apps \
                        and devices, create an app password for KOReader, then use your moreader \
                        username and that app password and press Login."
        }),
    )
}

/// `GET /koreader/healthcheck`
pub(crate) async fn healthcheck() -> Json<Value> {
    Json(json!({ "state": "OK" }))
}

/// `GET /koreader/users/auth`
pub(crate) async fn auth(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    sync_user(&state, &ip, &headers).await?;
    Ok(Json(json!({ "authorized": "OK" })))
}

#[derive(Deserialize)]
pub(crate) struct PutProgress {
    document: String,
    /// KOReader sends a string; a number is accepted too.
    progress: Value,
    percentage: f64,
    #[serde(default)]
    device: String,
    #[serde(default)]
    device_id: String,
}

fn valid_document(document: &str) -> bool {
    !document.is_empty()
        && document.chars().count() <= MAX_DOCUMENT_CHARS
        && !document.chars().any(char::is_control)
}

fn bad(message: &str) -> ApiError {
    ApiError::bad_request("invalid_request", message)
}

/// `PUT /koreader/syncs/progress`
pub(crate) async fn put_progress(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    ApiJson(body): ApiJson<PutProgress>,
) -> Result<Json<Value>, ApiError> {
    let user = sync_user(&state, &ip, &headers).await?;
    if !valid_document(&body.document) {
        return Err(bad("document must be 1 to 256 printable characters."));
    }
    let progress = match &body.progress {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => return Err(bad("progress must be a string.")),
    };
    if progress.chars().count() > MAX_PROGRESS_CHARS {
        return Err(bad("progress is too long."));
    }
    if !body.percentage.is_finite() {
        return Err(bad("percentage must be a number."));
    }
    let now = unix_now();
    let stored = kosync::Progress {
        user_id: user.id,
        document: body.document.clone(),
        progress,
        percentage: body.percentage.clamp(0.0, 1.0),
        device: body.device.chars().take(MAX_DEVICE_CHARS).collect(),
        device_id: body.device_id.chars().take(MAX_DEVICE_CHARS).collect(),
        updated_at: now,
    };
    let before = kosync::get_progress(&state.db, user.id, &stored.document).await?;
    let moved = before.is_none_or(|b| b.progress != stored.progress);
    kosync::put_progress(&state.db, &stored).await?;
    // The KOReader position is stored; mirroring it to the web reader must not fail the push.
    if let Err(e) = mirror_to_web(&state, &user.access, &stored, moved).await {
        tracing::warn!(error = ?e, "cannot copy a KOReader position to the web progress");
    }
    Ok(Json(json!({ "document": body.document, "timestamp": now })))
}

/// The item a KOReader document hash belongs to. Hashes of files that were never looked at are
/// computed on a miss, so the first push for a new book already links. A hash that belongs to
/// an item the user may not see (ADR 0014) is treated as unknown.
async fn document_item(
    state: &AppState,
    access: &db::access::Access,
    document: &str,
) -> Result<Option<kosync::DocumentItem>, ApiError> {
    if let Some(found) = kosync::item_for_document(&state.db, access, document).await? {
        return Ok(Some(found));
    }
    hash_new_files(state).await;
    Ok(kosync::item_for_document(&state.db, access, document).await?)
}

/// Write a pushed KOReader position to the user's web `progress` row of the same item. `moved`: it
/// is not the position KOReader pushed the last time.
async fn mirror_to_web(
    state: &AppState,
    access: &db::access::Access,
    p: &kosync::Progress,
    moved: bool,
) -> Result<(), ApiError> {
    let Some(target) = document_item(state, access, &p.document).await? else {
        return Ok(());
    };
    let mut percent = (p.percentage * 100.0).clamp(0.0, 100.0);
    let koreader = json!({
        "document": p.document,
        "progress": p.progress,
        "device": p.device,
    });
    // For an EPUB: the row as it is now, and what the book says about both places.
    let mut web = None;
    let mut found = Survey::default();
    if target.kind == ItemKind::Epub {
        web = progress::get(&state.db, p.user_id, target.item_id).await?;
        let locator = web.as_ref().map(|w| parse_locator(&w.locator_json));
        found = places::survey(
            state,
            target.item_id,
            target.file_id,
            Some(p.progress.clone()),
            locator.clone(),
        )
        .await?;
        // KOReader jumped to the place we sent it and says so: nothing has moved, and the web's
        // own locator is the better one.
        if locator.is_some_and(|l| l.get("koreader").is_none())
            && found
                .stored_pointer
                .as_deref()
                .is_some_and(|sent| same_pointer(sent, &p.progress))
        {
            return Ok(());
        }
    }
    let (locator, position_s) = match target.kind {
        ItemKind::Pdf => {
            let mut locations = json!({ "totalProgression": p.percentage });
            // For a PDF KOReader's `progress` is the page number (1-based, like ours).
            if let Ok(page) = p.progress.trim().parse::<i64>()
                && page >= 1
            {
                locations["position"] = json!(page);
            }
            (
                json!({ "href": "pdf", "locations": locations, "koreader": koreader }),
                None,
            )
        }
        ItemKind::Epub | ItemKind::Mobi | ItemKind::Fb2 => match &found.pushed {
            // The place is found in the book: a locator the web and the app open at.
            Some(spot) => {
                let mut locations = json!({ "progression": spot.progression });
                if let Some(total) = spot.total_progression {
                    locations["totalProgression"] = json!(total);
                    // Ours is the start of the page, so the last page would never finish the
                    // book: there KOReader's percentage counts.
                    if percent < FINISHED_PERCENT {
                        percent = (total * 100.0).min(FINISHED_PERCENT - 0.01);
                    }
                }
                (
                    json!({
                        "href": spot.href,
                        "type": "application/xhtml+xml",
                        "locations": locations,
                        "text": { "before": spot.before, "after": spot.after },
                        "koreader": koreader,
                    }),
                    None,
                )
            }
            // Not found (or MOBI and FB2, whose pointers are of another kind): only the fraction
            // of the book is shared, which the web restores from.
            None => (
                json!({
                    "href": "",
                    "locations": { "totalProgression": p.percentage },
                    "koreader": koreader,
                }),
                None,
            ),
        },
        // Comics keep a page locator (`{type: "comic", page, pages}`) that KOReader's position
        // does not map to yet; audio is never synced with KOReader.
        ItemKind::Comic | ItemKind::Audio => return Ok(()),
    };
    let new = NewProgress {
        locator_json: locator.to_string(),
        percent,
        position_s,
        updated_at: p.updated_at,
        device_id: None,
    };
    // Last write wins, as for PUT /items/{id}/progress, but never backwards over another device:
    // a newer web row, or one further on, stays (`Stale`).
    let compared = match (&web, &found.pushed, &found.stored) {
        (Some(web), Some(pushed), Some(stored)) => Some(Compared {
            locator_json: &web.locator_json,
            behind: pushed.is_behind(stored),
        }),
        _ => None,
    };
    let push = KoreaderPush {
        device: &p.device,
        moved,
        compared,
    };
    progress::put_from_koreader(
        &state.db,
        p.user_id,
        target.item_id,
        &new,
        push,
        p.updated_at,
    )
    .await?;
    Ok(())
}

fn parse_locator(json: &str) -> Value {
    serde_json::from_str(json).unwrap_or(Value::Null)
}

/// The web row is further on than what KOReader pushed, by another device, in a book that is not
/// finished: the push did not replace it. By percent, for when the places are not known.
fn kept_ahead(web: &progress::Progress, locator: &Value, pushed: &kosync::Progress) -> bool {
    web.percent > pushed.percentage * 100.0
        && web.percent < FINISHED_PERCENT
        && locator["koreader"]["device"].as_str() != Some(pushed.device.as_str())
}

/// The position of the web or the app as a KOReader answer, if its row is newer than the stored
/// KOReader push (or was kept because it is further on) and KOReader can use it: a PDF page, or an
/// EPUB place that can be written as a pointer. See the module docs.
async fn web_position_for_koreader(
    state: &AppState,
    access: &db::access::Access,
    document: &str,
    pushed: Option<&kosync::Progress>,
) -> Result<Option<Value>, ApiError> {
    let user_id = access.user_id;
    let Some(target) = document_item(state, access, document).await? else {
        return Ok(None);
    };
    if !matches!(target.kind, ItemKind::Pdf | ItemKind::Epub) {
        return Ok(None);
    }
    let Some(web) = progress::get(&state.db, user_id, target.item_id).await? else {
        return Ok(None);
    };
    let locator = parse_locator(&web.locator_json);
    let newer = pushed.is_none_or(|p| web.updated_at > p.updated_at);

    let (progress, device) = if target.kind == ItemKind::Pdf {
        if !newer && pushed.is_some_and(|p| !kept_ahead(&web, &locator, p)) {
            return Ok(None);
        }
        let Some(page) = locator["locations"]["position"]
            .as_i64()
            .filter(|page| *page >= 1)
        else {
            return Ok(None);
        };
        (page.to_string(), "moreader web".to_owned())
    } else {
        // A row KOReader wrote itself is answered with KOReader's own record.
        if locator.get("koreader").is_some() {
            return Ok(None);
        }
        let found = places::survey(
            state,
            target.item_id,
            target.file_id,
            pushed.map(|p| p.progress.clone()),
            Some(locator.clone()),
        )
        .await?;
        let Some(pointer) = found.stored_pointer else {
            return Ok(None);
        };
        if let Some(p) = pushed {
            let ahead = match (&found.pushed, &found.stored) {
                (Some(kobo), Some(ours)) => kobo.is_behind(ours) && web.percent < FINISHED_PERCENT,
                _ => kept_ahead(&web, &locator, p),
            };
            if !(newer || ahead) || same_pointer(&p.progress, &pointer) {
                return Ok(None);
            }
        }
        let device = match web.device_id {
            Some(id) => devices::list_for_user(&state.db, user_id)
                .await?
                .into_iter()
                .find(|d| d.id == id)
                .map(|d| d.name),
            None => None,
        };
        (pointer, device.unwrap_or_else(|| "moreader web".to_owned()))
    };
    Ok(Some(json!({
        "document": document,
        "progress": progress,
        "percentage": (web.percent / 100.0).clamp(0.0, 1.0),
        "device": device,
        "device_id": "moreader-web",
        "timestamp": web.updated_at,
    })))
}

/// `GET /koreader/syncs/progress/{document}`
pub(crate) async fn get_progress(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    ApiPath(document): ApiPath<String>,
) -> Result<Json<Value>, ApiError> {
    let user = sync_user(&state, &ip, &headers).await?;
    let stored = kosync::get_progress(&state.db, user.id, &document).await?;
    if let Some(web) =
        web_position_for_koreader(&state, &user.access, &document, stored.as_ref()).await?
    {
        return Ok(Json(web));
    }
    let Some(p) = stored else {
        // KOReader shows "No progress found for this document".
        return Ok(Json(json!({})));
    };
    Ok(Json(json!({
        "document": p.document,
        "progress": p.progress,
        "percentage": p.percentage,
        "device": p.device,
        "device_id": p.device_id,
        "timestamp": p.updated_at,
    })))
}

/// A KOReader reading position and the book it belongs to, if known.
#[derive(Debug, Serialize, ToSchema)]
pub struct KoreaderProgress {
    /// KOReader's name for the book: the hash of the file.
    pub document: String,
    /// KOReader's own position (an xpointer for EPUB, a page number for PDF).
    pub progress: String,
    /// 0 to 1.
    pub percentage: f64,
    pub device: String,
    pub device_id: String,
    /// Unix seconds.
    pub updated_at: i64,
    /// The library file whose KOReader partial MD5 is `document`. `null` if no file of the library
    /// has this hash (another book, or KOReader's "filename" matching method).
    pub file_id: Option<i64>,
    pub item_id: Option<i64>,
    pub work_id: Option<i64>,
}

/// The KOReader sync positions of the signed-in user, most recent first, each linked to the item
/// it belongs to when the file's hash is known. Hashes of new files are computed on demand, in the
/// background when there are many: the first call after a big scan may need repeating.
#[utoipa::path(
    get, path = "/api/v1/koreader/progress", operation_id = "list_koreader_progress", tag = "items",
    security(("bearer" = []), ("cookie" = [])),
    responses(
        (status = 200, body = Vec<KoreaderProgress>),
        (status = 401, description = "Not signed in", body = ErrorBody),
    )
)]
pub(crate) async fn list_progress(
    State(state): State<AppState>,
    user: AuthUser,
) -> Result<Json<Vec<KoreaderProgress>>, ApiError> {
    let mut rows = kosync::list_progress(&state.db, &user.access).await?;
    if rows.iter().any(|m| m.file_id.is_none()) {
        hash_new_files(&state).await;
        rows = kosync::list_progress(&state.db, &user.access).await?;
    }
    Ok(Json(
        rows.into_iter()
            .map(|m| KoreaderProgress {
                document: m.progress.document,
                progress: m.progress.progress,
                percentage: m.progress.percentage,
                device: m.progress.device,
                device_id: m.progress.device_id,
                updated_at: m.progress.updated_at,
                file_id: m.file_id,
                item_id: m.item_id,
                work_id: m.work_id,
            })
            .collect(),
    ))
}
