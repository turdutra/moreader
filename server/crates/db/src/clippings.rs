//! Clippings (ADR 0023): quotes, page regions, pages and audiobook moments the user keeps in the
//! Journal. Private to their user, like reviews.
//!
//! A clipping belongs to a work and names the item its place is in. It is visible when the viewer
//! may see the work and, while the item exists, the item. When a missing item is purged the
//! clipping stays (with `item_id` NULL), and the library the item was in is what is checked from
//! then on; an item moved to another work takes its clippings along (migration 0016). The places are checked by the caller; this module stores them. Deleting
//! keeps a tombstone for the changes feed.

use std::collections::HashMap;

use domain::link::fold;
use sqlx::FromRow;

use crate::access::Access;
use crate::series::READING_ORDER;
use crate::{Db, Error, Result};

/// The most live clippings one user may keep of one item.
pub const MAX_CLIPPINGS_PER_ITEM: i64 = 5000;

#[derive(Debug, Clone, PartialEq, FromRow)]
pub struct Clipping {
    pub id: String,
    pub user_id: i64,
    pub work_id: i64,
    /// `None` once the item was purged, and while it is in the trash.
    pub item_id: Option<i64>,
    /// The kind of the item (`epub`, `comic`, ...).
    pub item_kind: Option<String>,
    /// The page count of the item, where known.
    pub item_pages: Option<i64>,
    /// `quote`, `region`, `page` or `moment`.
    pub kind: String,
    pub locator_json: Option<String>,
    pub quote: Option<String>,
    pub page_index: Option<i64>,
    pub rect_x: Option<f64>,
    pub rect_y: Option<f64>,
    pub rect_w: Option<f64>,
    pub rect_h: Option<f64>,
    pub position_s: Option<f64>,
    pub span_s: Option<f64>,
    pub note: Option<String>,
    pub source_highlight_id: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
}

/// A part of a page, as fractions of its width and height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// Where a clipping is, what [`add`] stores (only the fields of its kind are set).
#[derive(Debug, Clone, Default)]
pub struct NewClipping {
    pub id: String,
    pub kind: &'static str,
    pub locator_json: Option<String>,
    pub quote: Option<String>,
    pub page_index: Option<i64>,
    pub rect: Option<Rect>,
    pub position_s: Option<f64>,
    pub span_s: Option<f64>,
    pub note: Option<String>,
    pub source_highlight_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AddOutcome {
    Created(Clipping),
    /// The user already had it: the same id, or a copy of the same highlight.
    Existing(Clipping),
}

/// An item in the trash (ADR 0030) is as good as gone: there is nowhere to open.
const COLUMNS: &str = "c.id, c.user_id, c.work_id, c.kind, c.locator_json, c.quote, c.page_index,
    c.rect_x, c.rect_y, c.rect_w, c.rect_h, c.position_s, c.span_s, c.note, c.source_highlight_id,
    c.created_at, c.updated_at, c.deleted_at,
    CASE WHEN i.trashed_at IS NULL THEN c.item_id END AS item_id,
    i.kind AS item_kind, i.pages AS item_pages";
const FROM: &str = "FROM clippings c LEFT JOIN items i ON i.id = c.item_id";

/// The work of the viewer's clipping `c` is visible, and its item while there is one; once it is
/// gone, the library it was in.
fn visible(access: &Access) -> String {
    if access.is_unrestricted() {
        return "1".to_owned();
    }
    format!(
        "{work} AND ((c.item_id IS NULL AND {library})
              OR EXISTS (SELECT 1 FROM items ci WHERE ci.id = c.item_id AND {item}))",
        work = access.kept_row_cond("c"),
        library = access.library_cond("c.library_id"),
        item = access.kept_item_cond("ci")
    )
}

/// What the text search looks at.
fn search_text(quote: Option<&str>, note: Option<&str>) -> String {
    fold(&format!(
        "{} {}",
        quote.unwrap_or_default(),
        note.unwrap_or_default()
    ))
}

async fn by_id(conn: &mut sqlx::SqliteConnection, id: &str) -> Result<Option<Clipping>> {
    let row = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLUMNS} FROM clippings c LEFT JOIN items i ON i.id = c.item_id WHERE c.id = ?"
    )))
    .bind(id)
    .fetch_optional(conn)
    .await?;
    Ok(row)
}

/// Keep a clipping of `item_id` (the caller has checked that the user may see it). The same id
/// again returns the stored one (a retry), or brings a deleted one back with the new content; a
/// second copy of the same highlight returns the first. An id that is another user's, item's or
/// kind's is [`Error::Conflict`].
pub async fn add(
    db: &Db,
    user_id: i64,
    item_id: i64,
    new: &NewClipping,
    now: i64,
) -> Result<AddOutcome> {
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    let found = by_id(&mut tx, &new.id).await?;
    let revive = match found {
        Some(f) if f.user_id != user_id || f.item_id != Some(item_id) || f.kind != new.kind => {
            return Err(Error::Conflict);
        }
        Some(f) if f.deleted_at.is_none() => return Ok(AddOutcome::Existing(f)),
        Some(_) => true,
        None => false,
    };
    if let Some(highlight) = &new.source_highlight_id {
        let copy: Option<String> = sqlx::query_scalar(
            "SELECT id FROM clippings WHERE user_id = ? AND item_id = ?
                 AND source_highlight_id = ? AND deleted_at IS NULL",
        )
        .bind(user_id)
        .bind(item_id)
        .bind(highlight)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some(id) = copy
            && let Some(row) = by_id(&mut tx, &id).await?
        {
            return Ok(AddOutcome::Existing(row));
        }
    }
    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM clippings WHERE user_id = ? AND item_id = ? AND deleted_at IS NULL",
    )
    .bind(user_id)
    .bind(item_id)
    .fetch_one(&mut *tx)
    .await?;
    if count >= MAX_CLIPPINGS_PER_ITEM {
        return Err(Error::Invalid(format!(
            "At most {MAX_CLIPPINGS_PER_ITEM} clippings per item."
        )));
    }
    let statement = if revive {
        "UPDATE clippings SET work_id = (SELECT work_id FROM items WHERE id = ?3),
             library_id = (SELECT library_id FROM items WHERE id = ?3),
             locator_json = ?5, quote = ?6, page_index = ?7, rect_x = ?8, rect_y = ?9,
             rect_w = ?10, rect_h = ?11, position_s = ?12, span_s = ?13, note = ?14,
             source_highlight_id = ?15, search_text = ?16, created_at = ?17, updated_at = ?17,
             deleted_at = NULL
         WHERE id = ?1 AND user_id = ?2 AND kind = ?4"
    } else {
        "INSERT INTO clippings (id, user_id, work_id, item_id, library_id, kind, locator_json, quote,
             page_index, rect_x, rect_y, rect_w, rect_h, position_s, span_s, note,
             source_highlight_id, search_text, created_at, updated_at)
         SELECT ?1, ?2, work_id, id, library_id, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
                ?17, ?17
         FROM items WHERE id = ?3"
    };
    sqlx::query(statement)
        .bind(&new.id)
        .bind(user_id)
        .bind(item_id)
        .bind(new.kind)
        .bind(&new.locator_json)
        .bind(&new.quote)
        .bind(new.page_index)
        .bind(new.rect.map(|r| r.x))
        .bind(new.rect.map(|r| r.y))
        .bind(new.rect.map(|r| r.w))
        .bind(new.rect.map(|r| r.h))
        .bind(new.position_s)
        .bind(new.span_s)
        .bind(&new.note)
        .bind(&new.source_highlight_id)
        .bind(search_text(new.quote.as_deref(), new.note.as_deref()))
        .bind(now)
        .execute(&mut *tx)
        .await?;
    let row = by_id(&mut tx, &new.id)
        .await?
        .ok_or_else(|| Error::Invalid("No such item.".to_owned()))?;
    tx.commit().await?;
    Ok(AddOutcome::Created(row))
}

/// A live clipping of the viewer that they may still see.
pub async fn get(db: &Db, access: &Access, id: &str) -> Result<Option<Clipping>> {
    let row = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLUMNS} {FROM}
         WHERE c.id = ? AND c.user_id = ? AND c.deleted_at IS NULL AND {}",
        visible(access)
    )))
    .bind(id)
    .bind(access.user_id)
    .fetch_optional(db.pool())
    .await?;
    Ok(row)
}

/// Which clippings [`page`] returns. Empty fields do not filter.
#[derive(Debug, Clone, Copy, Default)]
pub struct ClippingFilter<'a> {
    pub kind: Option<&'a str>,
    pub work_id: Option<i64>,
    /// Every work of this series, the volumes in reading order and in a volume in the order of
    /// the book (`book_order` is then implied).
    pub series_id: Option<i64>,
    /// Words of the quote or the note, without regard to case, accents and punctuation.
    pub q: Option<&'a str>,
    /// The order of the book (item, then place) instead of newest first.
    pub book_order: bool,
}

/// The order of one book: item, then place in it.
const PLACE_ORDER: &str = "c.item_id,
     COALESCE(c.page_index, c.position_s,
              json_extract(c.locator_json, '$.locations.totalProgression'),
              json_extract(c.locator_json, '$.locations.position')),
     c.created_at, c.id";
const NEWEST_FIRST: &str = "c.created_at DESC, c.id DESC";

/// One page of the viewer's clippings, newest first or in the order of the book, with how many
/// match in all and where the page starts. With `around` (a clipping id) the page is the one
/// that clipping is on; if the filter leaves it out, `offset` is used.
pub async fn page(
    db: &Db,
    access: &Access,
    filter: &ClippingFilter<'_>,
    limit: i64,
    offset: i64,
    around: Option<&str>,
) -> Result<(i64, i64, Vec<Clipping>)> {
    let q = filter.q.filter(|q| !q.trim().is_empty()).map(fold);
    // A search of punctuation alone folds to nothing and finds nothing.
    if q.as_deref() == Some("") {
        return Ok((0, offset, Vec::new()));
    }
    // Only what is asked for, so that SQLite can use the index on the work, and does not look at
    // the works at all when nothing is asked about them.
    let when = |asked: bool, cond: &'static str, param: &'static str| {
        if asked {
            cond.to_owned()
        } else {
            format!("{param} IS NULL")
        }
    };
    let from = format!(
        "{FROM} {works} WHERE c.user_id = ?1 AND c.deleted_at IS NULL
             AND {kind} AND {work} AND {text} AND {series} AND {visible}",
        works = if filter.series_id.is_some() {
            "JOIN works w ON w.id = c.work_id"
        } else {
            ""
        },
        kind = when(filter.kind.is_some(), "c.kind = ?2", "?2"),
        work = when(filter.work_id.is_some(), "c.work_id = ?3", "?3"),
        text = when(q.is_some(), "instr(c.search_text, ?4) > 0", "?4"),
        series = when(
            filter.series_id.is_some(),
            "c.work_id IN (SELECT sw.id FROM works sw WHERE sw.series_id = ?5)",
            "?5"
        ),
        visible = visible(access),
    );
    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT COUNT(*) {from}")))
        .bind(access.user_id)
        .bind(filter.kind)
        .bind(filter.work_id)
        .bind(&q)
        .bind(filter.series_id)
        .fetch_one(db.pool())
        .await?;
    let order = if filter.series_id.is_some() {
        format!("{READING_ORDER}, {PLACE_ORDER}")
    } else if filter.book_order {
        format!("c.work_id, {PLACE_ORDER}")
    } else {
        NEWEST_FIRST.to_owned()
    };
    let mut offset = offset;
    if let Some(around) = around {
        let ids: Vec<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT c.id {from} ORDER BY {order}"
        )))
        .bind(access.user_id)
        .bind(filter.kind)
        .bind(filter.work_id)
        .bind(&q)
        .bind(filter.series_id)
        .fetch_all(db.pool())
        .await?;
        if let Some(at) = ids.iter().position(|id| id == around) {
            let at = i64::try_from(at).unwrap_or(0);
            offset = at / limit.max(1) * limit.max(1);
        }
    }
    let rows = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLUMNS} {from} ORDER BY {order} LIMIT ?6 OFFSET ?7"
    )))
    .bind(access.user_id)
    .bind(filter.kind)
    .bind(filter.work_id)
    .bind(&q)
    .bind(filter.series_id)
    .bind(limit)
    .bind(offset)
    .fetch_all(db.pool())
    .await?;
    Ok((total, offset, rows))
}

/// Every live clipping of the viewer that they may see, by work, item and place (for the export).
pub async fn all(db: &Db, access: &Access) -> Result<Vec<Clipping>> {
    let rows = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLUMNS} {FROM}
         WHERE c.user_id = ? AND c.deleted_at IS NULL AND {}
         ORDER BY c.work_id, {PLACE_ORDER}",
        visible(access)
    )))
    .bind(access.user_id)
    .fetch_all(db.pool())
    .await?;
    Ok(rows)
}

/// How many previews a card of the Journal has.
pub const PREVIEWS: i64 = 3;

/// The columns of a preview (the whole text: the caller cuts it).
const PREVIEW_COLUMNS: &str = "c.id, c.work_id, c.kind, c.quote, c.note,
    CASE WHEN i.trashed_at IS NULL THEN c.item_id END AS item_id,
    CASE WHEN c.item_id IS NOT NULL AND i.trashed_at IS NULL THEN i.kind END AS item_kind,
    c.page_index,
    c.rect_x, c.rect_y, c.rect_w, c.rect_h, c.position_s, c.created_at";

/// A clipping as a card of the Journal shows it.
#[derive(Debug, Clone, PartialEq, FromRow)]
pub struct Preview {
    pub id: String,
    pub work_id: i64,
    pub kind: String,
    pub quote: Option<String>,
    pub note: Option<String>,
    pub item_id: Option<i64>,
    pub item_kind: Option<String>,
    pub page_index: Option<i64>,
    pub rect_x: Option<f64>,
    pub rect_y: Option<f64>,
    pub rect_w: Option<f64>,
    pub rect_h: Option<f64>,
    pub position_s: Option<f64>,
    pub created_at: i64,
}

/// How many visible clippings the viewer has of each work, and when the newest was made.
pub(crate) async fn counts_by_work(db: &Db, access: &Access) -> Result<HashMap<i64, (i64, i64)>> {
    let rows: Vec<(i64, i64, i64)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT c.work_id, COUNT(*), MAX(c.created_at) {FROM}
         WHERE c.user_id = ? AND c.deleted_at IS NULL AND {} GROUP BY c.work_id",
        visible(access)
    )))
    .bind(access.user_id)
    .fetch_all(db.pool())
    .await?;
    Ok(rows
        .into_iter()
        .map(|(work, count, newest)| (work, (count, newest)))
        .collect())
}

/// The newest [`PREVIEWS`] visible clippings of the viewer of each of these works, newest first.
pub(crate) async fn previews(
    db: &Db,
    access: &Access,
    work_ids: &[i64],
) -> Result<HashMap<i64, Vec<Preview>>> {
    let rows: Vec<Preview> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT * FROM (
             SELECT {PREVIEW_COLUMNS},
                 ROW_NUMBER() OVER (PARTITION BY c.work_id ORDER BY {NEWEST_FIRST}) AS rn
             {FROM} WHERE c.user_id = ? AND c.deleted_at IS NULL
                 AND c.work_id IN (SELECT value FROM json_each(?)) AND {}
         ) WHERE rn <= {PREVIEWS} ORDER BY work_id, rn",
        visible(access)
    )))
    .bind(access.user_id)
    .bind(serde_json::to_string(work_ids).unwrap_or_else(|_| "[]".to_owned()))
    .fetch_all(db.pool())
    .await?;
    let mut map: HashMap<i64, Vec<Preview>> = HashMap::new();
    for preview in rows {
        map.entry(preview.work_id).or_default().push(preview);
    }
    Ok(map)
}

/// Per work, the newest clipping of the viewer whose quote or note says `q` (already folded).
pub(crate) async fn matching_by_work(
    db: &Db,
    access: &Access,
    q: &str,
) -> Result<HashMap<i64, Preview>> {
    let rows: Vec<Preview> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT * FROM (
             SELECT {PREVIEW_COLUMNS},
                 ROW_NUMBER() OVER (PARTITION BY c.work_id ORDER BY {NEWEST_FIRST}) AS rn
             {FROM} WHERE c.user_id = ? AND c.deleted_at IS NULL
                 AND instr(c.search_text, ?) > 0 AND {}
         ) WHERE rn = 1",
        visible(access)
    )))
    .bind(access.user_id)
    .bind(q)
    .fetch_all(db.pool())
    .await?;
    Ok(rows.into_iter().map(|p| (p.work_id, p)).collect())
}

/// What to change. `None` keeps a field; for the note `Some(None)` clears it.
#[derive(Debug, Clone, Default)]
pub struct ClippingPatch {
    pub note: Option<Option<String>>,
    pub rect: Option<Rect>,
    pub position_s: Option<f64>,
    pub span_s: Option<f64>,
}

/// Change a live clipping of the viewer. `None`: there is no such one that they may see.
pub async fn update(
    db: &Db,
    access: &Access,
    id: &str,
    patch: &ClippingPatch,
    now: i64,
) -> Result<Option<Clipping>> {
    let Some(current) = get(db, access, id).await? else {
        return Ok(None);
    };
    let note = patch.note.clone().unwrap_or(current.note);
    sqlx::query(
        "UPDATE clippings SET note = ?1, rect_x = COALESCE(?2, rect_x),
             rect_y = COALESCE(?3, rect_y), rect_w = COALESCE(?4, rect_w),
             rect_h = COALESCE(?5, rect_h), position_s = COALESCE(?6, position_s),
             span_s = COALESCE(?7, span_s), search_text = ?8, updated_at = ?9
         WHERE id = ?10 AND user_id = ?11 AND deleted_at IS NULL",
    )
    .bind(&note)
    .bind(patch.rect.map(|r| r.x))
    .bind(patch.rect.map(|r| r.y))
    .bind(patch.rect.map(|r| r.w))
    .bind(patch.rect.map(|r| r.h))
    .bind(patch.position_s)
    .bind(patch.span_s)
    .bind(search_text(current.quote.as_deref(), note.as_deref()))
    .bind(now)
    .bind(id)
    .bind(access.user_id)
    .execute(db.pool())
    .await?;
    get(db, access, id).await
}

/// Delete a live clipping of the viewer (a tombstone stays). `false`: there is no such one.
pub async fn delete(db: &Db, user_id: i64, id: &str, now: i64) -> Result<bool> {
    let done = sqlx::query(
        "UPDATE clippings SET deleted_at = ?1, updated_at = ?1
         WHERE id = ?2 AND user_id = ?3 AND deleted_at IS NULL",
    )
    .bind(now)
    .bind(id)
    .bind(user_id)
    .execute(db.pool())
    .await?;
    Ok(done.rows_affected() > 0)
}

/// The viewer's clippings changed at or after `since`, tombstones included, that they may see.
/// Oldest change first.
pub async fn changed_since(db: &Db, access: &Access, since: i64) -> Result<Vec<Clipping>> {
    let rows = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLUMNS} {FROM}
         WHERE c.user_id = ? AND c.updated_at >= ? AND {}
         ORDER BY c.updated_at, c.id",
        visible(access)
    )))
    .bind(access.user_id)
    .bind(since)
    .fetch_all(db.pool())
    .await?;
    Ok(rows)
}
