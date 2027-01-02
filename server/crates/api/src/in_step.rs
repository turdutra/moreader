//! `GET /api/v1/works/{id}/in-step` (ADR 0040, level 1): where an ebook and its audiobook are the
//! same. The map is made when it is first asked for and kept; the pairing is `domain::in_step`'s
//! business, the zip `scanner::epubchapter`'s, this reads both and stores the result.

use std::collections::HashSet;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;
use std::time::{Duration, Instant};

use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use db::in_step::StoredMap;
use db::{ItemKind, access::Access, in_step, items, libraries};
use domain::in_step::{Audio, Map, Text, TocEntry};
use domain::xpointer::Chapter;
use scanner::epubchapter::{EpubZip, Spine, TocLink};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use utoipa::{IntoParams, ToSchema};

use crate::error::{ApiError, ApiPath, ApiQuery, ErrorBody};
use crate::serve::open_in_root_blocking;
use crate::session::AuthUser;
use crate::state::{AppState, unix_now};

/// Part of both fingerprints: raised when the pairing changes, so that every map is made anew.
const VERSION: u32 = 1;
const LEVEL: i64 = 1;
/// The most of each kind a book with several copies is tried with.
pub(crate) const TRIED: usize = 3;
/// Bounds of reading a whole book: its files, their bytes, and the time.
pub(crate) const MAX_FILES: usize = 3_000;
pub(crate) const MAX_TEXT_BYTES: u64 = 64 * 1024 * 1024;
const MAX_TIME: Duration = Duration::from_secs(20);
/// A book that took longer is tried again after this long: the disk may have been busy.
const SLOW_AGAIN_SECS: i64 = 3600;

/// Reading the files took longer than [`MAX_TIME`], which says nothing about the book.
#[derive(Debug, PartialEq)]
struct TooSlow;

/// The words of a place, from a moment on.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct InStepTitle {
    pub seconds: f64,
    pub title: String,
}

/// The map itself, as it is stored.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Anchors {
    anchors: Vec<(f64, usize, f64)>,
    chapters: Vec<String>,
    titles: Vec<InStepTitle>,
}

impl From<Map> for Anchors {
    fn from(map: Map) -> Self {
        Self {
            anchors: map
                .anchors
                .iter()
                .map(|a| (a.seconds, a.chapter, a.progression))
                .collect(),
            chapters: map.chapters,
            titles: map
                .titles
                .into_iter()
                .map(|(seconds, title)| InStepTitle { seconds, title })
                .collect(),
        }
    }
}

/// An ebook and its audiobook in step.
#[derive(Debug, Serialize, ToSchema)]
pub struct InStep {
    /// 1: an anchor for each chapter. 2: for each sentence.
    pub level: i64,
    pub ebook_item_id: i64,
    pub audio_item_id: i64,
    /// `[seconds on the whole audiobook, index into chapters, progression in that file]`, in
    /// order. Between two anchors a place is estimated in proportion; before the first and after
    /// the last the two formats are not in step.
    #[schema(value_type = Vec<Vec<f64>>)]
    pub anchors: Vec<(f64, usize, f64)>,
    /// The `href` of every file of the EPUB's spine.
    pub chapters: Vec<String>,
    /// The words of the places.
    pub titles: Vec<InStepTitle>,
    pub made_at: i64,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct InStepQuery {
    /// The ebook or audiobook being opened: only pairs with it are looked at.
    pub item: Option<i64>,
}

/// Where the ebook and the audiobook of a book are the same. Of several copies: the pair the user
/// used last, else the first one that can be matched.
#[utoipa::path(
    get, path = "/api/v1/works/{id}/in-step", operation_id = "in_step", tag = "progress",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Work id"), InStepQuery),
    responses(
        (status = 200, description = "The map", body = InStep),
        (status = 204, description = "No map: the book has only one of the two formats, or they cannot be matched"),
        (status = 304, description = "Unchanged (`If-None-Match`)"),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "No such work or item", body = ErrorBody),
    )
)]
pub(crate) async fn get(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(work_id): ApiPath<i64>,
    ApiQuery(query): ApiQuery<InStepQuery>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    crate::access::require_work(&state, &user.access, work_id).await?;
    let pairs = pairs(&state, &user.access, work_id, query.item).await?;
    // The sentences of a pair where there are some, else the chapters of the first pair that can be
    // matched.
    for &(ebook, audio) in &pairs {
        let Some(aligned) = crate::alignment::in_use(&state, ebook, audio).await? else {
            continue;
        };
        // Asked at every opening of the book, and thousands of anchors long: what the caller has
        // is recognised before they are read.
        let etag = aligned.etag("map");
        if matches_etag(&headers, &etag) {
            return Ok(unchanged(&etag));
        }
        let Some(map) = aligned.in_step(&state).await? else {
            continue;
        };
        return json(written(&map)?, &etag);
    }
    for (ebook, audio) in pairs {
        let Some(map) = of_pair(&state, ebook, audio).await? else {
            continue;
        };
        let body = written(&map)?;
        let hash = Sha256::digest(&body);
        let etag = format!(
            "\"{:016x}\"",
            u64::from_be_bytes(hash[..8].try_into().map_err(ApiError::internal)?)
        );
        if matches_etag(&headers, &etag) {
            return Ok(unchanged(&etag));
        }
        return json(body, &etag);
    }
    // Most books have no audiobook: that is an answer, not an error.
    Ok(StatusCode::NO_CONTENT.into_response())
}

/// A sentence of the ebook and when it is said.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct InStepSentence {
    /// Seconds on the whole audiobook.
    pub start: f64,
    pub end: f64,
    /// Characters into the chapter's text: the text of its `<body>` with white space collapsed.
    pub offset: usize,
    pub length: usize,
    /// The sentence as it is in the file, white space collapsed to one space.
    pub text: String,
}

/// The sentences of one file of the EPUB.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct InStepChapter {
    /// Index into the map's `chapters`.
    pub chapter: usize,
    pub href: String,
    /// Characters of the chapter's text, what `offset` and `length` count in.
    pub length: usize,
    pub sentences: Vec<InStepSentence>,
}

/// The sentences that were found in the audiobook, in the order of the book.
#[derive(Debug, Serialize, ToSchema)]
pub struct InStepSentences {
    pub ebook_item_id: i64,
    pub audio_item_id: i64,
    pub made_at: i64,
    pub chapters: Vec<InStepChapter>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SentencesQuery {
    /// The ebook or audiobook being opened: only pairs with it are looked at.
    pub item: Option<i64>,
    /// Only this chapter (index into the map's `chapters`); without it the whole book.
    pub chapter: Option<usize>,
}

/// The sentences and their times, for following the voice (ADR 0040, level 2).
#[utoipa::path(
    get, path = "/api/v1/works/{id}/in-step/sentences", operation_id = "in_step_sentences", tag = "progress",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Work id"), SentencesQuery),
    responses(
        (status = 200, description = "The sentences", body = InStepSentences),
        (status = 204, description = "No alignment of sentences for this book"),
        (status = 304, description = "Unchanged (`If-None-Match`)"),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "No such work or item", body = ErrorBody),
    )
)]
pub(crate) async fn sentences(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(work_id): ApiPath<i64>,
    ApiQuery(query): ApiQuery<SentencesQuery>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    crate::access::require_work(&state, &user.access, work_id).await?;
    for (ebook, audio) in pairs(&state, &user.access, work_id, query.item).await? {
        let Some(aligned) = crate::alignment::in_use(&state, ebook, audio).await? else {
            continue;
        };
        // The text is read from the book, so what the caller has is recognised before that.
        let etag = aligned.etag(&format!("sentences {:?}", query.chapter));
        if matches_etag(&headers, &etag) {
            return Ok(unchanged(&etag));
        }
        let Some(found) = aligned.sentences(&state, query.chapter).await? else {
            continue;
        };
        return json(written(&found)?, &etag);
    }
    Ok(StatusCode::NO_CONTENT.into_response())
}

fn written(answer: &impl Serialize) -> Result<Vec<u8>, ApiError> {
    serde_json::to_vec(answer).map_err(ApiError::internal)
}

fn json(body: Vec<u8>, etag: &str) -> Result<Response, ApiError> {
    let mut response = ([(header::CONTENT_TYPE, "application/json")], body).into_response();
    cache_headers(&mut response, etag);
    Ok(response)
}

fn unchanged(etag: &str) -> Response {
    let mut response = StatusCode::NOT_MODIFIED.into_response();
    cache_headers(&mut response, etag);
    response
}

fn matches_etag(headers: &HeaderMap, etag: &str) -> bool {
    headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| {
            v.split(',')
                .any(|v| v.trim().trim_start_matches("W/") == etag)
        })
}

/// The `ETag` is sent as a weak one, or the answer would be taken for a file and not be compressed
/// (`webui::with_compression`).
fn cache_headers(response: &mut Response, etag: &str) {
    let headers = response.headers_mut();
    if let Ok(value) = HeaderValue::from_str(&format!("W/{etag}")) {
        headers.insert(header::ETAG, value);
    }
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-cache"),
    );
}

/// The pairs of a work that the user may see, the ones used last first; with `wanted`, only those
/// with that item.
async fn pairs(
    state: &AppState,
    access: &Access,
    work_id: i64,
    wanted: Option<i64>,
) -> Result<Vec<(i64, i64)>, ApiError> {
    let mut ebooks = in_step::candidates(&state.db, access, work_id, ItemKind::Epub).await?;
    let mut audios = in_step::candidates(&state.db, access, work_id, ItemKind::Audio).await?;
    if let Some(item) = wanted {
        if ebooks.iter().any(|c| c.item_id == item) {
            ebooks.retain(|c| c.item_id == item);
        } else if audios.iter().any(|c| c.item_id == item) {
            audios.retain(|c| c.item_id == item);
        } else {
            return Err(crate::access::no_such_item());
        }
    }
    let mut out = Vec::new();
    for ebook in ebooks.iter().take(TRIED) {
        for audio in audios.iter().take(TRIED) {
            out.push((ebook.item_id, audio.item_id));
        }
    }
    Ok(out)
}

/// The map of one pair, from the table or made now. The caller has checked that the user may see
/// both items.
pub(crate) async fn of_pair(
    state: &AppState,
    ebook: i64,
    audio: i64,
) -> Result<Option<InStep>, ApiError> {
    // MOBI and FB2 are ebooks too, but only an EPUB has places a map can name.
    let Some(file) = items::files(&state.db, ebook)
        .await?
        .into_iter()
        .find(|f| f.missing_since.is_none() && f.path.to_ascii_lowercase().ends_with(".epub"))
    else {
        return Ok(None);
    };
    let Some(heard) = heard(state, audio).await? else {
        return Ok(None);
    };
    let ebook_fingerprint = format!("{VERSION}:{}:{}", file.fingerprint, file.size);
    let found = in_step::get(&state.db, ebook, audio).await?;
    if found.as_ref().is_some_and(|r| {
        r.is_of(&too_slow(&ebook_fingerprint), &heard.fingerprint)
            && (0..SLOW_AGAIN_SECS).contains(&(unix_now() - r.made_at))
    }) {
        return Ok(None);
    }
    let mut row = found.filter(|r| r.is_of(&ebook_fingerprint, &heard.fingerprint));
    if row.is_none() {
        let Some(library) = libraries::get(&state.db, file.library_id).await? else {
            return Ok(None);
        };
        let pair = Pair {
            ebook,
            audio,
            epub: (library.root, file.path),
            ebook_fingerprint,
            heard,
        };
        // In its own task: it goes on when the request is given up, so that its turn lasts as long as
        // the work, and whoever asks next finds the map instead of starting again.
        row = tokio::spawn(make(state.clone(), pair))
            .await
            .map_err(ApiError::internal)??;
    }
    let Some(StoredMap {
        map_json: Some(json),
        level,
        made_at,
        ..
    }) = row
    else {
        return Ok(None);
    };
    let map: Anchors = serde_json::from_str(&json).map_err(ApiError::internal)?;
    Ok(Some(InStep {
        level,
        ebook_item_id: ebook,
        audio_item_id: audio,
        anchors: map.anchors,
        chapters: map.chapters,
        titles: map.titles,
        made_at,
    }))
}

/// What is noted for an ebook whose reading took too long, in place of its fingerprint.
fn too_slow(ebook_fingerprint: &str) -> String {
    format!("{ebook_fingerprint}:slow")
}

/// Two items a map is made of.
struct Pair {
    ebook: i64,
    audio: i64,
    /// The folder of its library, and the path in it.
    epub: (String, String),
    ebook_fingerprint: String,
    heard: Heard,
}

/// Makes the map of a pair and keeps it, when its turn comes. `None`: the ebook cannot be opened now.
async fn make(state: AppState, pair: Pair) -> Result<Option<StoredMap>, ApiError> {
    let Pair {
        ebook,
        audio,
        epub: (root, path),
        ebook_fingerprint,
        heard,
    } = pair;
    let _turn = state
        .places
        .turns
        .acquire()
        .await
        .map_err(ApiError::internal)?;
    // Made while this one waited.
    let row = in_step::get(&state.db, ebook, audio)
        .await?
        .filter(|r| r.is_of(&ebook_fingerprint, &heard.fingerprint));
    if row.is_some() {
        return Ok(row);
    }
    let tracks = match heard.files {
        Some((library, paths)) => libraries::get(&state.db, library)
            .await?
            .map(|library| (library.root, paths)),
        None => None,
    };
    let chapters = heard.audio;
    let made = tokio::task::spawn_blocking(move || {
        let opened = open_in_root_blocking(Path::new(&root), &path).ok()?;
        let text = match read_book(opened, MAX_TIME) {
            Ok(Some(text)) => text,
            Ok(None) => return Some(Ok(None)),
            Err(slow) => return Some(Err(slow)),
        };
        let titles = match tracks {
            Some((root, paths)) => track_titles(Path::new(&root), &paths, MAX_TIME),
            None => Ok(None),
        };
        let slow = titles.is_err();
        let tagged = titles.ok().flatten().and_then(|titles| {
            let mut audio = chapters.clone();
            for (chapter, title) in audio.chapters.iter_mut().zip(titles) {
                chapter.0 = title;
            }
            domain::in_step::pair(&text, &audio)
        });
        let map = tagged.or_else(|| domain::in_step::pair(&text, &chapters));
        Some(if map.is_none() && slow {
            Err(TooSlow)
        } else {
            Ok(map)
        })
    })
    .await;
    let mut ebook_fingerprint = ebook_fingerprint;
    let map = match made {
        // A file that cannot be opened now may open later: nothing is noted.
        Ok(None) => return Ok(None),
        Ok(Some(Ok(map))) => map,
        Ok(Some(Err(TooSlow))) => {
            tracing::info!(
                ebook,
                "pairing a book with its audiobook took too long: later"
            );
            ebook_fingerprint = too_slow(&ebook_fingerprint);
            None
        }
        // A panic over a hostile file: no map of this file.
        Err(e) => {
            tracing::warn!(ebook, error = %e, "cannot pair a book with its audiobook");
            None
        }
    };
    let map_json = map
        .map(|m| serde_json::to_string(&Anchors::from(m)))
        .transpose()
        .map_err(ApiError::internal)?;
    let new = StoredMap {
        ebook_fingerprint,
        audio_fingerprint: heard.fingerprint,
        level: LEVEL,
        map_json,
        made_at: unix_now(),
    };
    // The answer does not depend on its being kept (a full disk, a book that just went).
    if let Err(e) = in_step::put(&state.db, ebook, audio, &new).await {
        crate::state::not_noted(&e);
    }
    Ok(Some(new))
}

pub(crate) struct Heard {
    pub(crate) audio: Audio,
    fingerprint: String,
    /// When the chapters are the files: their library and paths, whose title tags say more than
    /// the names when the map is made.
    files: Option<(i64, Vec<String>)>,
}

/// An audiobook's chapters: its chapter list, else (a file a chapter) its files, by their names
/// until the map is made.
pub(crate) async fn heard(state: &AppState, item_id: i64) -> Result<Option<Heard>, ApiError> {
    let Some(item) = items::get(&state.db, item_id).await? else {
        return Ok(None);
    };
    let files: Vec<_> = items::files(&state.db, item_id)
        .await?
        .into_iter()
        .filter(|f| f.missing_since.is_none())
        .collect();
    let mut chapters: Vec<(String, f64)> = items::chapters(&state.db, item_id)
        .await?
        .into_iter()
        .filter_map(|c| Some((c.title, c.start_s?)))
        .collect();
    let summed: Option<f64> = files.iter().map(|f| f.duration_s).sum();
    let Some(duration_s) = summed.filter(|d| *d > 0.0).or(item.duration_s) else {
        return Ok(None);
    };
    let by_files = chapters.len() < 2 && files.len() > 1 && summed.is_some();
    if by_files {
        let mut at = 0.0;
        chapters = files
            .iter()
            .map(|f| {
                let name = Path::new(&f.path).file_stem().unwrap_or_default();
                let chapter = (name.to_string_lossy().into_owned(), at);
                at += f.duration_s.unwrap_or_default();
                chapter
            })
            .collect();
    }
    chapters.sort_by(|a, b| a.1.total_cmp(&b.1));

    let mut hash = Sha256::new();
    hash.update(format!("{VERSION}|{duration_s:.1}"));
    for file in &files {
        hash.update(format!("|{}:{}", file.fingerprint, file.size));
    }
    for (title, start) in &chapters {
        hash.update(format!("|{start:.2}\u{1f}{title}"));
    }
    let fingerprint = hash
        .finalize()
        .iter()
        .take(16)
        .map(|b| format!("{b:02x}"))
        .collect();
    Ok(Some(Heard {
        audio: Audio {
            chapters,
            duration_s,
        },
        fingerprint,
        files: by_files
            .then(|| files.first().map(|f| f.library_id))
            .flatten()
            .map(|library| (library, files.iter().map(|f| f.path.clone()).collect())),
    }))
}

/// The title tag of every file, when each has one and they tell the files apart. LibriVox names
/// its files by their number alone, and says in the tag which chapters they hold.
fn track_titles(
    root: &Path,
    paths: &[String],
    limit: Duration,
) -> Result<Option<Vec<String>>, TooSlow> {
    let started = Instant::now();
    let title = |path: &String| {
        // The check that the file is inside the library.
        open_in_root_blocking(root, path).ok()?;
        let info = scanner::audio::read_with(&root.join(path), false).ok()?;
        info.track_title.filter(|t| !t.trim().is_empty())
    };
    let mut titles = Vec::with_capacity(paths.len());
    for path in paths {
        if started.elapsed() > limit {
            return Err(TooSlow);
        }
        let Some(title) = title(path) else {
            return Ok(None);
        };
        titles.push(title);
    }
    let different: HashSet<&String> = titles.iter().collect();
    Ok((different.len() * 2 > titles.len()).then_some(titles))
}

/// The characters of a document that is not well-formed XHTML: what is outside its tags.
fn rough_length(markup: &str) -> usize {
    let (mut inside, mut space, mut length) = (false, true, 0);
    for c in markup.chars() {
        match c {
            '<' => inside = true,
            '>' => inside = false,
            _ if inside => {}
            _ if c.is_ascii_whitespace() => {
                length += usize::from(!space);
                space = true;
            }
            _ => {
                length += 1;
                space = false;
            }
        }
    }
    length
}

/// The files of the spine with the length of their text, and the contents with their places.
/// `None` for what is no EPUB, has no contents or is beyond the bounds.
fn read_book(file: File, limit: Duration) -> Result<Option<Text>, TooSlow> {
    let started = Instant::now();
    let Some((mut zip, spine, contents)) = open_book(file) else {
        return Ok(None);
    };
    let mut text = Text::default();
    let mut offsets = vec![0; contents.len()];
    for (index, item) in spine.items.iter().enumerate() {
        if started.elapsed() > limit {
            return Err(TooSlow);
        }
        text.hrefs.push(item.path.clone());
        let markup = (item.linear && item.markup)
            .then(|| zip.chapter(item))
            .flatten();
        let Some(markup) = markup else {
            text.lengths.push(0);
            continue;
        };
        let Some(chapter) = Chapter::parse(&markup) else {
            text.lengths.push(rough_length(&markup));
            continue;
        };
        text.lengths.push(chapter.len());
        for (offset, entry) in offsets.iter_mut().zip(&contents) {
            if entry.file == index
                && let Some(id) = &entry.fragment
            {
                // Thousands of entries into one long file: each is looked for from its start.
                if started.elapsed() > limit {
                    return Err(TooSlow);
                }
                *offset = chapter.offset_of_id(id).unwrap_or(0);
            }
        }
        // Project Gutenberg's licence is not part of the book.
        if text.end.is_none() {
            text.end = chapter.offset_of_id("pg-footer").map(|at| (index, at));
        }
    }
    text.entries = contents
        .into_iter()
        .zip(offsets)
        .map(|(entry, offset)| TocEntry {
            title: entry.title,
            file: entry.file,
            offset,
            depth: entry.depth,
        })
        .collect();
    Ok(Some(text))
}

fn open_book(file: File) -> Option<(EpubZip, Spine, Vec<TocLink>)> {
    // A file that is no zip is found out at its first bytes, before the directory is sought.
    let mut reader = BufReader::new(file.try_clone().ok()?);
    let mut magic = [0; 2];
    reader.read_exact(&mut magic).ok()?;
    if magic != *b"PK" {
        return None;
    }
    let mut zip = EpubZip::open(file)?;
    let spine = zip.spine()?;
    let size: u64 = spine.items.iter().map(|i| i.size).sum();
    if spine.items.len() > MAX_FILES || size > MAX_TEXT_BYTES {
        return None;
    }
    let contents = zip.contents(&spine);
    (!contents.is_empty()).then_some((zip, spine, contents))
}

#[cfg(test)]
mod tests {
    use db::items::{NewItem, NewItemFile};

    use super::*;

    /// Running out of time says nothing about the book, unlike a file that is no book.
    #[test]
    fn too_slow_is_not_the_same_as_no_book() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("b.epub");
        let container =
            b"<container><rootfiles><rootfile full-path=\"c.opf\"/></rootfiles></container>";
        let package = b"<package><manifest>\
            <item id=\"a\" href=\"a.xhtml\" media-type=\"application/xhtml+xml\"/>\
            <item id=\"n\" href=\"n.xhtml\" media-type=\"application/xhtml+xml\" properties=\"nav\"/>\
            </manifest><spine><itemref idref=\"a\"/></spine></package>";
        let nav = b"<html xmlns:epub=\"e\"><body><nav epub:type=\"toc\"><ol>\
            <li><a href=\"a.xhtml\">One</a></li></ol></nav></body></html>";
        scanner::testutil::write_zip(
            &path,
            &[
                ("META-INF/container.xml", container),
                ("c.opf", package),
                ("n.xhtml", nav),
                ("a.xhtml", b"<html><body><p>Words.</p></body></html>"),
            ],
        );
        let read = |limit| read_book(File::open(&path).unwrap(), limit).map(|t| t.is_some());
        assert_eq!(read(MAX_TIME), Ok(true));
        assert_eq!(read(Duration::ZERO), Err(TooSlow));
        std::fs::write(&path, b"no book").unwrap();
        assert_eq!(read(Duration::ZERO), Ok(false));

        let tracks = [String::from("b.epub")];
        let titles = |limit| track_titles(dir.path(), &tracks, limit);
        assert_eq!(titles(MAX_TIME), Ok(None));
        assert_eq!(titles(Duration::ZERO), Err(TooSlow));
    }

    /// Else a client that gives up before a slow book is done has it read again each time.
    #[tokio::test]
    async fn a_map_is_kept_when_the_request_is_given_up() {
        let db = db::Db::open_in_memory().await.unwrap();
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("b.epub"), b"no zip, so no map").unwrap();
        let root = folder.path().to_str().unwrap();
        let library = libraries::create(&db, "L", root, None).await.unwrap().id;
        let work = db::works::insert(&db, &db::works::NewWork::default())
            .await
            .unwrap();
        let mut ids = Vec::new();
        for (kind, path, duration_s) in [
            (ItemKind::Epub, "b.epub", None),
            (ItemKind::Audio, "b.m4b", Some(60.0)),
        ] {
            let item = NewItem {
                library_id: library,
                work_id: work,
                kind,
                root_path: path.into(),
                duration_s,
                pages: None,
                files: vec![NewItemFile {
                    path: path.into(),
                    fingerprint: path.into(),
                    size: 1,
                    track_no: None,
                    duration_s,
                }],
            };
            ids.push(items::insert(&db, &item).await.unwrap());
        }
        let (ebook, audio) = (ids[0], ids[1]);
        let state = AppState::new(db);

        let others = state.places.turns.acquire_many(2).await.unwrap();
        let given_up =
            tokio::time::timeout(Duration::from_secs(1), of_pair(&state, ebook, audio)).await;
        assert!(given_up.is_err(), "it has to wait for its turn");
        drop(others);
        let kept = async {
            while in_step::get(&state.db, ebook, audio)
                .await
                .unwrap()
                .is_none()
            {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(10), kept)
            .await
            .expect("the answer is noted");
    }
}
