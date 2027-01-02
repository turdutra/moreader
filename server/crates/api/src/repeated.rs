//! Pages that scan groups repeat in many volumes (ADR 0039 slice 13): the suggestions of a
//! series, hiding and showing a page, and the background pass that notes the checksums of the
//! comics that are there. All of it for those who may identify books (ADR 0022).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;
use std::time::Duration;

use axum::Json;
use axum::extract::State;
use db::repeated::{self as store, Comic, Decision, Scope, Target};
use db::{Db, items, libraries};
use domain::repeated::{Content, groups, is_noted, noted};
use scanner::archive::{ArchiveFormat, ComicArchive};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::error::{ApiError, ApiPath, ApiQuery, ErrorBody};
use crate::pages::{comic_file, no_such_page, page_contents};
use crate::serve::{ResolveError, open_in_root, resolve_dir_in_root};
use crate::session::IdentifyUser;
use crate::state::{AppState, unix_now};

/// The most comics of a series whose checksums are noted while somebody waits for the answer.
const READ_NOW: usize = 500;
/// How long the background pass rests between two comics, so that readers get the disk.
const REST: Duration = Duration::from_millis(20);

/// One page of a group.
#[derive(Debug, Serialize, ToSchema)]
pub struct RepeatedPage {
    pub item_id: i64,
    pub work_id: i64,
    /// As in `GET /api/v1/items/{id}/pages`.
    pub index: u32,
    /// The title of the book.
    pub label: String,
}

/// A page to show for a group, and what `.../hide` and `.../show` take.
#[derive(Debug, Serialize, ToSchema)]
pub struct PageRef {
    pub item_id: i64,
    pub index: u32,
}

/// A picture that is in several comics of a series, or that was hidden in it.
#[derive(Debug, Serialize, ToSchema)]
pub struct RepeatedGroup {
    /// CRC-32 and size of the picture; null for a single page without a checksum.
    pub crc: Option<u32>,
    pub size: Option<u64>,
    pub hidden: bool,
    /// How many comics have it among their first or last five pages (a hidden one: at least 1).
    pub count: u32,
    /// Those comics, one page each, in reading order.
    pub pages: Vec<RepeatedPage>,
    pub sample: PageRef,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RepeatedPages {
    /// Hidden ones first, then by `count`.
    pub groups: Vec<RepeatedGroup>,
}

/// What hiding or showing a page concerns.
#[derive(Debug, Serialize, ToSchema)]
pub struct PageChange {
    /// How many comics of the series (or of the book, without one) have the picture.
    pub comics: u32,
    /// False: the page is not among the first or last five, where pictures are counted, so there
    /// may be more.
    pub exact: bool,
    /// The archive has no checksum for the page: only this page of this file is meant.
    pub page_only: bool,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct HideQuery {
    /// Only say what it would concern. Default false.
    dry_run: Option<bool>,
}

/// The suggestions and decisions of a series.
#[utoipa::path(
    get, path = "/api/v1/series/{id}/repeated-pages", operation_id = "get_repeated_pages",
    tag = "works",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Series id")),
    responses(
        (status = 200, body = RepeatedPages),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "No such series, or you may not identify books", body = ErrorBody),
    )
)]
pub(crate) async fn list(
    State(state): State<AppState>,
    IdentifyUser(user): IdentifyUser,
    ApiPath(id): ApiPath<i64>,
) -> Result<Json<RepeatedPages>, ApiError> {
    crate::access::require_series(&state, &user.access, id).await?;
    let db = &state.db;
    let scope = Scope {
        series_id: Some(id),
        work_id: 0,
    };
    let comics = store::comics(db, &user.access, scope).await?;
    let ids: Vec<i64> = comics.iter().map(|c| c.item_id).collect();
    read_marks(db, &ids).await?;
    let seen = store::seen(db, &ids).await?;
    let decisions = store::decisions(db, scope, &ids).await?;
    let hidden: BTreeSet<Content> = decisions
        .iter()
        .filter(|d| d.series_wide)
        .filter_map(|d| d.content)
        .collect();
    let elsewhere = store::hidden_elsewhere(db, scope, &seen).await?;
    let found = groups(comics.len(), &seen, &hidden, &elsewhere);
    Ok(Json(RepeatedPages {
        groups: describe(&comics, found, &decisions),
    }))
}

/// The groups as the answer says them: those found in the noted pages, then what was decided and
/// is in none (a page in the middle of a comic, a single page, a book that joined the series).
fn describe(
    comics: &[Comic],
    found: Vec<domain::repeated::Group>,
    decisions: &[Decision],
) -> Vec<RepeatedGroup> {
    // Reading order of the comics.
    let order: HashMap<i64, usize> = comics
        .iter()
        .enumerate()
        .map(|(at, c)| (c.item_id, at))
        .collect();
    let group = |content: Option<Content>, hidden: bool, pages: &[(i64, u32)]| {
        let mut pages: Vec<(usize, u32)> = pages
            .iter()
            .filter_map(|&(item, index)| Some((*order.get(&item)?, index)))
            .collect();
        pages.sort_unstable();
        let pages: Vec<RepeatedPage> = pages
            .into_iter()
            .map(|(at, index)| RepeatedPage {
                item_id: comics[at].item_id,
                work_id: comics[at].work_id,
                index,
                label: comics[at].label.clone(),
            })
            .collect();
        let sample = pages.first()?;
        Some(RepeatedGroup {
            crc: content.map(|c| c.crc32),
            size: content.map(|c| c.size),
            hidden,
            count: u32::try_from(pages.len()).unwrap_or(u32::MAX),
            sample: PageRef {
                item_id: sample.item_id,
                index: sample.index,
            },
            pages,
        })
    };
    let listed: BTreeSet<Content> = found.iter().map(|g| g.content).collect();
    let mut out: Vec<RepeatedGroup> = found
        .iter()
        .filter_map(|g| group(Some(g.content), g.hidden, &g.pages))
        .collect();
    let mut rest: BTreeMap<Content, (i64, u32)> = BTreeMap::new();
    let mut single = Vec::new();
    for d in decisions {
        let Some(item) = d.sample_item_id else {
            continue;
        };
        match d.content {
            Some(content) if !listed.contains(&content) => {
                rest.entry(content).or_insert((item, d.sample_index));
            }
            Some(_) => {}
            None => single.push((item, d.sample_index)),
        }
    }
    let rest = rest
        .into_iter()
        .filter_map(|(content, page)| group(Some(content), true, &[page]));
    let single = single
        .into_iter()
        .filter_map(|page| group(None, true, &[page]));
    // Hidden ones first.
    let at = out.iter().position(|g| !g.hidden).unwrap_or(out.len());
    let more: Vec<RepeatedGroup> = rest.chain(single).collect();
    out.splice(at..at, more);
    out
}

/// What `.../hide` and `.../show` share: the page, checked, and what it concerns.
struct Asked {
    item_id: i64,
    index: u32,
    content: Option<Content>,
    fingerprint: String,
    scope: Scope,
    change: PageChange,
}

async fn asked(
    state: &AppState,
    access: &db::access::Access,
    item_id: i64,
    index: u32,
) -> Result<Asked, ApiError> {
    let file = comic_file(state, access, item_id).await?;
    let contents = page_contents(state, &file).await?;
    let content = *contents
        .get(index as usize)
        .ok_or_else(|| no_such_page(index))?;
    let scope = store::scope_of(&state.db, item_id)
        .await?
        .ok_or_else(crate::access::no_such_item)?;
    let mut comics = BTreeSet::from([item_id]);
    if let Some(content) = content {
        let ids: Vec<i64> = store::comics(&state.db, access, scope)
            .await?
            .iter()
            .map(|c| c.item_id)
            .collect();
        read_marks(&state.db, &ids).await?;
        let seen = store::seen(&state.db, &ids).await?;
        comics.extend(
            seen.iter()
                .filter(|s| s.content == content)
                .map(|s| s.item_id),
        );
    }
    let count = u32::try_from(contents.len()).unwrap_or(u32::MAX);
    Ok(Asked {
        item_id,
        index,
        content,
        fingerprint: file.fingerprint,
        scope,
        change: PageChange {
            comics: u32::try_from(comics.len()).unwrap_or(u32::MAX),
            exact: content.is_none() || is_noted(index, count),
            page_only: content.is_none(),
        },
    })
}

impl Asked {
    fn target(&self) -> Target<'_> {
        Target {
            item_id: self.item_id,
            index: self.index,
            content: self.content,
            fingerprint: &self.fingerprint,
        }
    }
}

/// Hide a page, in every comic of the series that has the same picture.
#[utoipa::path(
    post, path = "/api/v1/items/{id}/pages/{index}/hide", operation_id = "hide_item_page",
    tag = "items",
    security(("bearer" = []), ("cookie" = [])),
    params(
        ("id" = i64, Path, description = "Item id of a comic"),
        ("index" = u32, Path, description = "Page number, 0 is the first"),
        HideQuery,
    ),
    responses(
        (status = 200, body = PageChange),
        (status = 400, description = "The first page is the cover and is never hidden (`cover_page`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such item or page, not a comic, or you may not identify books", body = ErrorBody),
    )
)]
pub(crate) async fn hide(
    State(state): State<AppState>,
    IdentifyUser(user): IdentifyUser,
    ApiPath((item_id, index)): ApiPath<(i64, u32)>,
    ApiQuery(query): ApiQuery<HideQuery>,
) -> Result<Json<PageChange>, ApiError> {
    let asked = asked(&state, &user.access, item_id, index).await?;
    if index == 0 {
        return Err(ApiError::bad_request(
            "cover_page",
            "The first page is the cover: it cannot be hidden.",
        ));
    }
    if !query.dry_run.unwrap_or(false) {
        store::hide(&state.db, asked.target(), asked.scope, user.id, unix_now()).await?;
    }
    Ok(Json(asked.change))
}

/// Show a hidden page again, in every comic of the series that has the same picture.
#[utoipa::path(
    post, path = "/api/v1/items/{id}/pages/{index}/show", operation_id = "show_item_page",
    tag = "items",
    security(("bearer" = []), ("cookie" = [])),
    params(
        ("id" = i64, Path, description = "Item id of a comic"),
        ("index" = u32, Path, description = "Page number, 0 is the first"),
    ),
    responses(
        (status = 200, body = PageChange),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such item or page, not a comic, or you may not identify books", body = ErrorBody),
    )
)]
pub(crate) async fn show(
    State(state): State<AppState>,
    IdentifyUser(user): IdentifyUser,
    ApiPath((item_id, index)): ApiPath<(i64, u32)>,
) -> Result<Json<PageChange>, ApiError> {
    let asked = asked(&state, &user.access, item_id, index).await?;
    store::show(&state.db, asked.target(), asked.scope).await?;
    Ok(Json(asked.change))
}

// --- noting the checksums ------------------------------------------------------------------------

/// Note the pages of those of `items` that have not been read yet (at most [`READ_NOW`]).
async fn read_marks(db: &Db, items: &[i64]) -> Result<(), ApiError> {
    let mut read = 0;
    for &item_id in items {
        let Some(file) = items::files(db, item_id)
            .await?
            .into_iter()
            .find(|f| f.missing_since.is_none())
        else {
            continue;
        };
        if !store::is_read(db, item_id, &file.fingerprint).await? {
            // What is noted already is answered also when nothing can be written.
            if let Err(e) = read_one(db, &file).await {
                crate::state::not_noted(&e);
                break;
            }
            read += 1;
            if read == READ_NOW {
                break;
            }
        }
    }
    Ok(())
}

/// Note the pages of one comic from the directory of its archive; nothing is unpacked. A file that
/// is not there now is left for later.
async fn read_one(db: &Db, file: &items::ItemFile) -> Result<(), db::Error> {
    let Some(library) = libraries::get(db, file.library_id).await? else {
        return Ok(());
    };
    let root = PathBuf::from(&library.root);
    let marks = match open_in_root(&root, &file.path).await {
        Ok(archive) => {
            let archive = archive.into_std().await;
            tokio::task::spawn_blocking(move || marks_of(archive))
                .await
                .unwrap_or_default()
        }
        // A folder of images has no checksums.
        Err(ResolveError::Missing) if resolve_dir_in_root(&root, &file.path).await.is_ok() => {
            Vec::new()
        }
        Err(_) => return Ok(()),
    };
    store::store(db, file.item_id, &file.fingerprint, &marks).await
}

/// The noted pages of an archive. One that cannot be read has none.
fn marks_of(mut archive: std::fs::File) -> Vec<(u32, Content)> {
    // A tar has no checksums, and listing it means a jump for every page: not opened.
    if !matches!(
        ArchiveFormat::sniff(&mut archive),
        Ok(Some(
            ArchiveFormat::Zip | ArchiveFormat::SevenZ | ArchiveFormat::Rar
        ))
    ) {
        return Vec::new();
    }
    let Ok(Some(archive)) = ComicArchive::open(archive) else {
        return Vec::new();
    };
    noted(archive.pages().iter().map(|page| {
        page.crc32.map(|crc32| Content {
            crc32,
            size: page.size,
        })
    }))
}

/// Note the pages of every comic that has not been read yet, one at a time: after a scan, and for
/// the comics that were there before this was kept. One pass at a time in the process; whoever
/// asks meanwhile runs after it and finds little to do.
pub async fn fill_page_marks(db: &Db) -> Result<(), db::Error> {
    static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _one = ONE.lock().await;
    let mut after = 0;
    loop {
        let unread = store::unread(db, after, 100).await?;
        let Some(&(last, _)) = unread.last() else {
            return Ok(());
        };
        after = last;
        for (_, file_id) in unread {
            if let Some(file) = items::get_file(db, file_id).await? {
                read_one(db, &file).await?;
                tokio::time::sleep(REST).await;
            }
        }
    }
}
