//! Folders (ADR 0014): a tree of virtual folders per user. A folder holds works (a normal folder,
//! optionally an ordered reading list) or is a *smart folder* whose contents are a saved filter
//! ([`crate::filter`]) evaluated for whoever looks. Folders never touch the files of the library.
//!
//! - **Tree**: `parent_id`, at most [`MAX_DEPTH`] levels, no cycles (the application checks, the
//!   triggers and the CHECK in migration 0008 back it up). Only a normal folder can be a parent.
//! - **Sharing**: a `shared` folder can be read (never changed) by every user; what they see in it
//!   is only the works *they* may access ([`crate::access`]).
//! - **Deleting** is a tombstone on the folder and on everything under it, for the changes feed.
//!   Removing a work from a folder is a tombstone on the `collection_works` row.
//! - **Order**: `collection_works.position` is the order of a reading list (`ordered`); sibling
//!   folders are ordered by `position` too.
//!
//! Every function that changes a folder takes the owner's `user_id` and finds nothing when the
//! folder is someone else's, so "not yours" and "does not exist" look the same.

use std::collections::HashMap;

use sqlx::{FromRow, Row};

use crate::access::Access;
use crate::filter::Filter;
use crate::works::{BROWSE, Extra, Sort, SortKey, WorkFilter, WorkMatch, WorkPage, push_match};
use crate::{Db, Error, Result};

/// Folders nest at most this deep (a root folder is level 1).
pub const MAX_DEPTH: i64 = 8;
/// The most folders one user may have (deleted ones do not count).
pub const MAX_PER_USER: i64 = 1000;
/// The most works one request may add or order.
pub const MAX_WORKS_PER_REQUEST: usize = 500;
/// The most works one folder may hold.
pub const MAX_WORKS_PER_FOLDER: i64 = 20_000;

#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Collection {
    pub id: i64,
    pub user_id: i64,
    pub parent_id: Option<i64>,
    pub depth: i64,
    pub name: String,
    pub description: Option<String>,
    /// `folder` or `smart`.
    pub kind: String,
    pub ordered: bool,
    pub filter_json: Option<String>,
    /// `private` or `shared`.
    pub visibility: String,
    pub cover_work_id: Option<i64>,
    pub position: i64,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
}

impl Collection {
    pub fn is_smart(&self) -> bool {
        self.kind == "smart"
    }

    pub fn is_shared(&self) -> bool {
        self.visibility == "shared"
    }
}

/// A folder as a list shows it: with its owner and how many works the viewer sees in it.
#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct CollectionRow {
    #[sqlx(flatten)]
    pub collection: Collection,
    pub owner: String,
    /// Works in the folder that the viewer may see; `None` for a smart folder (it is evaluated
    /// when opened), unless [`count_matches`] filled it in.
    pub work_count: Option<i64>,
    /// Only after [`count_matches`]: how many of those match the chips.
    #[sqlx(default)]
    pub matching_count: Option<i64>,
    /// Only after [`count_matches`]: how many of them the viewer finished.
    #[sqlx(default)]
    pub finished_count: Option<i64>,
}

/// What [`create`] needs. A smart folder has a `filter_json` (already checked by the caller with
/// [`Filter::parse`]) and is not `ordered`.
#[derive(Debug, Clone, Default)]
pub struct NewCollection {
    pub name: String,
    pub description: Option<String>,
    pub parent_id: Option<i64>,
    pub smart: bool,
    pub ordered: bool,
    pub filter_json: Option<String>,
    pub shared: bool,
}

/// What [`update`] changes. `None` leaves a field alone; `Some(None)` clears an optional one.
#[derive(Debug, Clone, Default)]
pub struct CollectionPatch {
    pub name: Option<String>,
    pub description: Option<Option<String>>,
    pub ordered: Option<bool>,
    /// Only for a smart folder; already checked by the caller.
    pub filter_json: Option<String>,
    pub shared: Option<bool>,
    pub cover_work_id: Option<Option<i64>>,
    pub position: Option<i64>,
}

fn invalid<T>(message: impl Into<String>) -> Result<T> {
    Err(Error::Invalid(message.into()))
}

/// A folder name: trimmed, 1 to 200 characters.
pub fn clean_name(name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 200 {
        return invalid("The name must be 1 to 200 characters.");
    }
    Ok(name.to_owned())
}

fn clean_description(text: Option<&str>) -> Result<Option<String>> {
    match text.map(str::trim).filter(|t| !t.is_empty()) {
        None => Ok(None),
        Some(t) if t.chars().count() > 5000 => {
            invalid("The description is too long (5000 characters).")
        }
        Some(t) => Ok(Some(t.to_owned())),
    }
}

/// A live folder of the user.
pub async fn get_own(db: &Db, user_id: i64, id: i64) -> Result<Option<Collection>> {
    let row = sqlx::query_as(
        "SELECT * FROM collections WHERE id = ? AND user_id = ? AND deleted_at IS NULL",
    )
    .bind(id)
    .bind(user_id)
    .fetch_optional(db.pool())
    .await?;
    Ok(row)
}

/// A live folder the viewer may read: their own, or another user's shared one.
pub async fn get_readable(db: &Db, viewer_id: i64, id: i64) -> Result<Option<Collection>> {
    let row = sqlx::query_as(
        "SELECT * FROM collections
         WHERE id = ? AND deleted_at IS NULL AND (user_id = ? OR visibility = 'shared')",
    )
    .bind(id)
    .bind(viewer_id)
    .fetch_optional(db.pool())
    .await?;
    Ok(row)
}

/// Make a folder at the end of its siblings. Errors ([`Error::Invalid`]): bad name, a parent that
/// is not the user's own normal folder, a tree deeper than [`MAX_DEPTH`], too many folders, a
/// smart folder without a filter or with `ordered`.
pub async fn create(db: &Db, user_id: i64, new: &NewCollection, now: i64) -> Result<Collection> {
    let name = clean_name(&new.name)?;
    let description = clean_description(new.description.as_deref())?;
    if new.smart {
        if new.filter_json.is_none() {
            return invalid("A smart folder needs a filter.");
        }
        if new.ordered {
            return invalid(
                "A smart folder cannot be a reading list: its order comes from the sort.",
            );
        }
    } else if new.filter_json.is_some() {
        return invalid("Only a smart folder has a filter.");
    }
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    let (count,): (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM collections WHERE user_id = ? AND deleted_at IS NULL")
            .bind(user_id)
            .fetch_one(&mut *tx)
            .await?;
    if count >= MAX_PER_USER {
        return invalid(format!("You can have at most {MAX_PER_USER} folders."));
    }
    let depth = match new.parent_id {
        None => 1,
        Some(parent_id) => {
            let parent: Option<(i64, String)> = sqlx::query_as(
                "SELECT depth, kind FROM collections
                 WHERE id = ? AND user_id = ? AND deleted_at IS NULL",
            )
            .bind(parent_id)
            .bind(user_id)
            .fetch_optional(&mut *tx)
            .await?;
            let Some((parent_depth, parent_kind)) = parent else {
                return invalid("The parent folder does not exist.");
            };
            if parent_kind != "folder" {
                return invalid("A smart folder cannot hold other folders.");
            }
            if parent_depth + 1 > MAX_DEPTH {
                return invalid(format!(
                    "Folders can be nested at most {MAX_DEPTH} levels deep."
                ));
            }
            parent_depth + 1
        }
    };
    let (position,): (i64,) = sqlx::query_as(
        "SELECT COALESCE(MAX(position) + 1, 0) FROM collections
         WHERE user_id = ? AND parent_id IS ? AND deleted_at IS NULL",
    )
    .bind(user_id)
    .bind(new.parent_id)
    .fetch_one(&mut *tx)
    .await?;
    let row = sqlx::query_as(
        "INSERT INTO collections (user_id, parent_id, depth, name, description, kind, ordered,
                                  filter_json, visibility, position, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?11) RETURNING *",
    )
    .bind(user_id)
    .bind(new.parent_id)
    .bind(depth)
    .bind(&name)
    .bind(&description)
    .bind(if new.smart { "smart" } else { "folder" })
    .bind(new.ordered)
    .bind(&new.filter_json)
    .bind(if new.shared { "shared" } else { "private" })
    .bind(position)
    .bind(now)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(row)
}

/// Change a folder of the user. `None`: it does not exist (or is not theirs). A cover must be a
/// work the user may see ([`Error::Invalid`] otherwise).
pub async fn update(
    db: &Db,
    access: &Access,
    id: i64,
    patch: &CollectionPatch,
    now: i64,
) -> Result<Option<Collection>> {
    let Some(current) = get_own(db, access.user_id, id).await? else {
        return Ok(None);
    };
    let name = match &patch.name {
        Some(n) => clean_name(n)?,
        None => current.name.clone(),
    };
    let description = match &patch.description {
        Some(d) => clean_description(d.as_deref())?,
        None => current.description.clone(),
    };
    let ordered = patch.ordered.unwrap_or(current.ordered);
    if ordered && current.is_smart() {
        return invalid("A smart folder cannot be a reading list.");
    }
    let filter_json = match &patch.filter_json {
        Some(f) if current.is_smart() => Some(f.clone()),
        Some(_) => return invalid("Only a smart folder has a filter."),
        None => current.filter_json.clone(),
    };
    let visibility = match patch.shared {
        Some(true) => "shared",
        Some(false) => "private",
        None => current.visibility.as_str(),
    };
    let cover = match patch.cover_work_id {
        Some(Some(work_id)) => {
            if !access.can_access_work(db, work_id).await? {
                return invalid("The cover must be a work you can see.");
            }
            Some(work_id)
        }
        Some(None) => None,
        None => current.cover_work_id,
    };
    let row = sqlx::query_as(
        "UPDATE collections
         SET name = ?, description = ?, ordered = ?, filter_json = ?, visibility = ?,
             cover_work_id = ?, position = ?, updated_at = ?
         WHERE id = ? AND user_id = ? AND deleted_at IS NULL RETURNING *",
    )
    .bind(&name)
    .bind(&description)
    .bind(ordered)
    .bind(&filter_json)
    .bind(visibility)
    .bind(cover)
    .bind(patch.position.unwrap_or(current.position))
    .bind(now)
    .bind(id)
    .bind(access.user_id)
    .fetch_all(db.pool())
    .await?
    .pop();
    Ok(row)
}

/// The ids of a folder and everything under it, as a recursive CTE named `sub`.
const SUBTREE: &str = "WITH RECURSIVE sub(id) AS (
        SELECT id FROM collections WHERE id = ?1 AND user_id = ?2
        UNION ALL
        SELECT c.id FROM collections c JOIN sub ON c.parent_id = sub.id)";

/// Move a folder under another of the user's normal folders, or to the top (`new_parent` is
/// `None`), at the end of its new siblings. [`Error::Invalid`] when the target is the folder
/// itself or inside it, is not a normal folder of the user, or the result would be deeper than
/// [`MAX_DEPTH`]. `None`: the folder does not exist.
pub async fn move_to(
    db: &Db,
    user_id: i64,
    id: i64,
    new_parent: Option<i64>,
    now: i64,
) -> Result<Option<Collection>> {
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    let current: Option<Collection> = sqlx::query_as(
        "SELECT * FROM collections WHERE id = ? AND user_id = ? AND deleted_at IS NULL",
    )
    .bind(id)
    .bind(user_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(current) = current else {
        return Ok(None);
    };
    let new_depth = match new_parent {
        None => 1,
        Some(parent_id) => {
            let parent: Option<(i64, String)> = sqlx::query_as(
                "SELECT depth, kind FROM collections
                 WHERE id = ? AND user_id = ? AND deleted_at IS NULL",
            )
            .bind(parent_id)
            .bind(user_id)
            .fetch_optional(&mut *tx)
            .await?;
            let Some((parent_depth, kind)) = parent else {
                return invalid("The target folder does not exist.");
            };
            if kind != "folder" {
                return invalid("A smart folder cannot hold other folders.");
            }
            let inside: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
                "{SUBTREE} SELECT EXISTS (SELECT 1 FROM sub WHERE id = ?3)"
            )))
            .bind(id)
            .bind(user_id)
            .bind(parent_id)
            .fetch_one(&mut *tx)
            .await?;
            if inside {
                return invalid("A folder cannot be moved into itself or one of its subfolders.");
            }
            parent_depth + 1
        }
    };
    // How many levels the subtree has below the folder (rows already deleted count: the CHECK
    // on `depth` covers every row).
    let (deepest,): (i64,) = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SUBTREE} SELECT COALESCE(MAX(c.depth), 0) FROM collections c JOIN sub ON sub.id = c.id"
    )))
    .bind(id)
    .bind(user_id)
    .fetch_one(&mut *tx)
    .await?;
    let below = (deepest - current.depth).max(0);
    if new_depth + below > MAX_DEPTH {
        return invalid(format!(
            "Folders can be nested at most {MAX_DEPTH} levels deep."
        ));
    }
    let (position,): (i64,) = sqlx::query_as(
        "SELECT COALESCE(MAX(position) + 1, 0) FROM collections
         WHERE user_id = ? AND parent_id IS ? AND deleted_at IS NULL AND id <> ?",
    )
    .bind(user_id)
    .bind(new_parent)
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query("UPDATE collections SET parent_id = ?, position = ?, updated_at = ? WHERE id = ?")
        .bind(new_parent)
        .bind(position)
        .bind(now)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    let delta = new_depth - current.depth;
    if delta != 0 {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "{SUBTREE} UPDATE collections SET depth = depth + ?3
             WHERE id IN (SELECT id FROM sub)"
        )))
        .bind(id)
        .bind(user_id)
        .bind(delta)
        .execute(&mut *tx)
        .await?;
    }
    let row = sqlx::query_as("SELECT * FROM collections WHERE id = ?")
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Some(row))
}

/// Delete a folder and everything under it (tombstones). `false`: it does not exist.
pub async fn delete(db: &Db, user_id: i64, id: i64, now: i64) -> Result<bool> {
    let done = sqlx::query(sqlx::AssertSqlSafe(format!(
        "{SUBTREE} UPDATE collections SET deleted_at = ?3, updated_at = ?3
         WHERE id IN (SELECT id FROM sub) AND deleted_at IS NULL"
    )))
    .bind(id)
    .bind(user_id)
    .bind(now)
    .execute(db.pool())
    .await?;
    Ok(done.rows_affected() > 0)
}

/// Which folders [`list`] returns.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Whose {
    /// The viewer's own and the shared ones of other users.
    #[default]
    MineAndShared,
    /// Only the viewer's own.
    Mine,
    /// Only other users' shared folders.
    SharedByOthers,
}

/// How [`list`] picks by parent.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum UnderParent {
    /// Every level (a flat list the client can turn into a tree).
    #[default]
    Any,
    /// Only the top level.
    Roots,
    /// The children of this folder.
    Of(i64),
}

/// The folders the viewer can see, by parent then position then name. `work_count` counts the
/// works of a normal folder that the viewer may see.
pub async fn list(
    db: &Db,
    access: &Access,
    whose: Whose,
    under: UnderParent,
) -> Result<Vec<CollectionRow>> {
    let me = access.user_id;
    let owner_cond = match whose {
        Whose::MineAndShared => format!("(c.user_id = {me} OR c.visibility = 'shared')"),
        Whose::Mine => format!("c.user_id = {me}"),
        Whose::SharedByOthers => format!("(c.user_id <> {me} AND c.visibility = 'shared')"),
    };
    let parent_cond = match under {
        UnderParent::Any => "1".to_owned(),
        UnderParent::Roots => "c.parent_id IS NULL".to_owned(),
        UnderParent::Of(id) => format!("c.parent_id = {id}"),
    };
    let sql = format!(
        "SELECT c.*, u.username AS owner,
                CASE WHEN c.kind = 'smart' THEN NULL ELSE
                  (SELECT COUNT(*) FROM collection_works cw JOIN works w ON w.id = cw.work_id
                   WHERE cw.collection_id = c.id AND cw.deleted_at IS NULL AND {work})
                END AS work_count
         FROM collections c JOIN users u ON u.id = c.user_id
         WHERE c.deleted_at IS NULL AND {owner_cond} AND {parent_cond}
         ORDER BY (c.user_id <> {me}), u.username COLLATE NOCASE, c.parent_id IS NOT NULL,
                  c.parent_id, c.position, c.name COLLATE NOCASE, c.id",
        work = access.work_cond("w")
    );
    let rows = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .fetch_all(db.pool())
        .await?;
    Ok(rows)
}

/// The most smart folders counted by one query (three result columns each; SQLite limits those
/// and the bound values of a statement).
const SMART_PER_QUERY: usize = 50;
/// The most smart folders counted for one list; each filter is tried on every work. The viewer's own
/// come first, so nobody waits for the shared ones of others.
const MAX_SMART_COUNTED: usize = 200;

/// Fill in `work_count`, `matching_count` (the works that also match `chips`) and
/// `finished_count` of `rows`, for the viewer, with the conditions of the works list: hidden
/// works and libraries are left out unless `include_hidden`. All normal folders take one grouped
/// query; smart folders share one pass over the works for every [`SMART_PER_QUERY`] of them. A
/// smart folder whose saved filter is no longer valid keeps `None`, and so do those after the first
/// [`MAX_SMART_COUNTED`].
pub async fn count_matches(
    db: &Db,
    access: &Access,
    rows: &mut [CollectionRow],
    chips: &WorkMatch,
    include_hidden: bool,
) -> Result<()> {
    let visible = if include_hidden {
        access.work_cond("w")
    } else {
        format!("{} AND {}", access.work_cond("w"), access.shown_cond("w"))
    };
    let finished = crate::reads::finished_sql(access.user_id, "w");

    let folders: Vec<i64> = rows
        .iter()
        .filter(|r| !r.collection.is_smart())
        .map(|r| r.collection.id)
        .collect();
    if !folders.is_empty() {
        let ids = serde_json::to_string(&folders).unwrap_or_else(|_| "[]".to_owned());
        let mut qb =
            sqlx::QueryBuilder::new("SELECT cw.collection_id, COUNT(*), COUNT(*) FILTER (WHERE ");
        push_match(&mut qb, access, chips);
        qb.push(format!(
            "), COUNT(*) FILTER (WHERE {finished})
             FROM collection_works cw JOIN works w ON w.id = cw.work_id
             WHERE cw.deleted_at IS NULL AND {visible}
               AND cw.collection_id IN (SELECT value FROM json_each("
        ))
        .push_bind(ids)
        .push(")) GROUP BY cw.collection_id");
        let found: Vec<(i64, i64, i64, i64)> = qb.build_query_as().fetch_all(db.pool()).await?;
        let found: HashMap<i64, (i64, i64, i64)> = found
            .into_iter()
            .map(|(id, all, matching, done)| (id, (all, matching, done)))
            .collect();
        for row in rows.iter_mut().filter(|r| !r.collection.is_smart()) {
            let (all, matching, done) = found.get(&row.collection.id).copied().unwrap_or_default();
            row.work_count = Some(all);
            row.matching_count = Some(matching);
            row.finished_count = Some(done);
        }
    }

    let smart: Vec<(usize, Filter)> = rows
        .iter()
        .enumerate()
        .filter(|(_, r)| r.collection.is_smart())
        .take(MAX_SMART_COUNTED)
        .filter_map(|(at, r)| {
            Some((
                at,
                Filter::parse(r.collection.filter_json.as_deref()?).ok()?,
            ))
        })
        .collect();
    for batch in smart.chunks(SMART_PER_QUERY) {
        // The chips and "finished" once per work, each folder's filter once per work. The
        // `LIMIT -1` keeps SQLite from folding the inner query into the counts, which would
        // evaluate every filter three times.
        let mut qb = sqlx::QueryBuilder::new("SELECT ");
        for i in 0..batch.len() {
            if i > 0 {
                qb.push(", ");
            }
            qb.push(format!(
                "COUNT(*) FILTER (WHERE m{i}), COUNT(*) FILTER (WHERE m{i} AND hit), \
                 COUNT(*) FILTER (WHERE m{i} AND done)"
            ));
        }
        qb.push(" FROM (SELECT ");
        push_match(&mut qb, access, chips);
        qb.push(format!(" AS hit, {finished} AS done"));
        for (i, (_, expr)) in batch.iter().enumerate() {
            qb.push(", (");
            expr.push_sql(&mut qb, access);
            qb.push(format!(") AS m{i}"));
        }
        qb.push(format!(" FROM {BROWSE} WHERE {visible} LIMIT -1)"));
        let counted = qb.build().fetch_one(db.pool()).await?;
        for (i, (at, _)) in batch.iter().enumerate() {
            rows[*at].work_count = Some(counted.try_get(3 * i)?);
            rows[*at].matching_count = Some(counted.try_get(3 * i + 1)?);
            rows[*at].finished_count = Some(counted.try_get(3 * i + 2)?);
        }
    }
    Ok(())
}

/// One folder the viewer may read, in the shape of [`list`].
pub async fn get_row(db: &Db, access: &Access, id: i64) -> Result<Option<CollectionRow>> {
    let me = access.user_id;
    let sql = format!(
        "SELECT c.*, u.username AS owner,
                CASE WHEN c.kind = 'smart' THEN NULL ELSE
                  (SELECT COUNT(*) FROM collection_works cw JOIN works w ON w.id = cw.work_id
                   WHERE cw.collection_id = c.id AND cw.deleted_at IS NULL AND {work})
                END AS work_count
         FROM collections c JOIN users u ON u.id = c.user_id
         WHERE c.id = ? AND c.deleted_at IS NULL AND (c.user_id = {me} OR c.visibility = 'shared')",
        work = access.work_cond("w")
    );
    let row = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .fetch_optional(db.pool())
        .await?;
    Ok(row)
}

/// Which of these ids are normal folders the viewer may read (their own or shared ones), in the
/// order given.
pub async fn usable(db: &Db, viewer_id: i64, ids: &[i64]) -> Result<Vec<i64>> {
    let found: Vec<i64> = sqlx::query_scalar(
        "SELECT id FROM collections
         WHERE deleted_at IS NULL AND kind = 'folder' AND (user_id = ? OR visibility = 'shared')
           AND id IN (SELECT value FROM json_each(?))",
    )
    .bind(viewer_id)
    .bind(serde_json::to_string(ids).unwrap_or_else(|_| "[]".to_owned()))
    .fetch_all(db.pool())
    .await?;
    Ok(ids
        .iter()
        .copied()
        .filter(|id| found.contains(id))
        .collect())
}

/// The viewer's own folders that contain the work (normal folders only), by name.
pub async fn of_work(db: &Db, user_id: i64, work_id: i64) -> Result<Vec<(i64, String)>> {
    let rows = sqlx::query_as(
        "SELECT c.id, c.name FROM collections c
         JOIN collection_works cw ON cw.collection_id = c.id
         WHERE c.user_id = ? AND c.deleted_at IS NULL AND cw.work_id = ? AND cw.deleted_at IS NULL
         ORDER BY c.name COLLATE NOCASE, c.id",
    )
    .bind(user_id)
    .bind(work_id)
    .fetch_all(db.pool())
    .await?;
    Ok(rows)
}

/// What [`add_works`] and [`set_order`] refuse, beyond [`Error`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorksOutcome {
    /// Done; how many works were added (or put in order).
    Done(u64),
    /// The folder does not exist, is not the user's, or is a smart folder.
    NoSuchFolder,
    /// One of the works does not exist or the user may not see it. Nothing changed.
    NoSuchWork,
}

fn distinct(ids: &[i64]) -> Vec<i64> {
    let mut seen = std::collections::HashSet::new();
    ids.iter().copied().filter(|id| seen.insert(*id)).collect()
}

/// Add works to the end of one of the user's normal folders. Works already in it stay where they
/// are; a work that was removed comes back at the end. All or nothing: a work the user may not
/// see makes [`WorksOutcome::NoSuchWork`].
pub async fn add_works(
    db: &Db,
    access: &Access,
    id: i64,
    work_ids: &[i64],
    now: i64,
) -> Result<WorksOutcome> {
    if work_ids.len() > MAX_WORKS_PER_REQUEST {
        return invalid(format!("At most {MAX_WORKS_PER_REQUEST} works at a time."));
    }
    let ids = distinct(work_ids);
    let visible = access.visible_work_ids(db, &ids).await?;
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    let folder: Option<Collection> = sqlx::query_as(
        "SELECT * FROM collections WHERE id = ? AND user_id = ? AND deleted_at IS NULL",
    )
    .bind(id)
    .bind(access.user_id)
    .fetch_optional(&mut *tx)
    .await?;
    match folder {
        Some(f) if !f.is_smart() => {}
        _ => return Ok(WorksOutcome::NoSuchFolder),
    }
    if visible.len() != ids.len() {
        return Ok(WorksOutcome::NoSuchWork);
    }
    let (members,): (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM collection_works WHERE collection_id = ? AND deleted_at IS NULL",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    if members + i64::try_from(ids.len()).unwrap_or(i64::MAX) > MAX_WORKS_PER_FOLDER {
        return invalid(format!(
            "A folder holds at most {MAX_WORKS_PER_FOLDER} works."
        ));
    }
    let (mut position,): (i64,) = sqlx::query_as(
        "SELECT COALESCE(MAX(position) + 1, 0) FROM collection_works WHERE collection_id = ?",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    let mut added = 0;
    for work_id in ids {
        let done = sqlx::query(
            "INSERT INTO collection_works (collection_id, work_id, position, added_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?4)
             ON CONFLICT (collection_id, work_id)
             DO UPDATE SET deleted_at = NULL, position = excluded.position,
                           added_at = excluded.added_at, updated_at = excluded.updated_at
                WHERE collection_works.deleted_at IS NOT NULL",
        )
        .bind(id)
        .bind(work_id)
        .bind(position)
        .bind(now)
        .execute(&mut *tx)
        .await?;
        if done.rows_affected() > 0 {
            added += 1;
            position += 1;
        }
    }
    if added > 0 {
        sqlx::query("UPDATE collections SET updated_at = ? WHERE id = ?")
            .bind(now)
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(WorksOutcome::Done(added))
}

/// Take a work out of one of the user's folders. `false`: the folder or the work in it is not there.
pub async fn remove_work(db: &Db, user_id: i64, id: i64, work_id: i64, now: i64) -> Result<bool> {
    let done = sqlx::query(
        "UPDATE collection_works SET deleted_at = ?1, updated_at = ?1
         WHERE collection_id = ?2 AND work_id = ?3 AND deleted_at IS NULL
           AND EXISTS (SELECT 1 FROM collections c
                       WHERE c.id = ?2 AND c.user_id = ?4 AND c.deleted_at IS NULL)",
    )
    .bind(now)
    .bind(id)
    .bind(work_id)
    .bind(user_id)
    .execute(db.pool())
    .await?;
    if done.rows_affected() > 0 {
        sqlx::query("UPDATE collections SET updated_at = ? WHERE id = ?")
            .bind(now)
            .bind(id)
            .execute(db.pool())
            .await?;
    }
    Ok(done.rows_affected() > 0)
}

/// Set the order of a reading list: the works in `work_ids` come first, in that order; works of
/// the folder that are not listed follow in their old order. Every listed work must be in the
/// folder ([`Error::Invalid`] otherwise). Only for a folder with `ordered`.
pub async fn set_order(
    db: &Db,
    user_id: i64,
    id: i64,
    work_ids: &[i64],
    now: i64,
) -> Result<WorksOutcome> {
    if work_ids.len() > MAX_WORKS_PER_FOLDER as usize {
        return invalid("Too many works.");
    }
    let ids = distinct(work_ids);
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    let folder: Option<Collection> = sqlx::query_as(
        "SELECT * FROM collections WHERE id = ? AND user_id = ? AND deleted_at IS NULL",
    )
    .bind(id)
    .bind(user_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(folder) = folder.filter(|f| !f.is_smart()) else {
        return Ok(WorksOutcome::NoSuchFolder);
    };
    if !folder.ordered {
        return invalid("This folder is not a reading list: turn on `ordered` first.");
    }
    let current: Vec<i64> = sqlx::query_scalar(
        "SELECT work_id FROM collection_works WHERE collection_id = ? AND deleted_at IS NULL
         ORDER BY position, added_at, work_id",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?;
    let members: std::collections::HashSet<i64> = current.iter().copied().collect();
    if let Some(stranger) = ids.iter().find(|w| !members.contains(w)) {
        return invalid(format!("Work {stranger} is not in this folder."));
    }
    let listed: std::collections::HashSet<i64> = ids.iter().copied().collect();
    let order: Vec<i64> = ids
        .iter()
        .copied()
        .chain(current.iter().copied().filter(|w| !listed.contains(w)))
        .collect();
    let mut changed = 0;
    for (position, work_id) in (0_i64..).zip(&order) {
        let done = sqlx::query(
            "UPDATE collection_works SET position = ?1, updated_at = ?2
             WHERE collection_id = ?3 AND work_id = ?4 AND position <> ?1",
        )
        .bind(position)
        .bind(now)
        .bind(id)
        .bind(work_id)
        .execute(&mut *tx)
        .await?;
        changed += done.rows_affected();
    }
    if changed > 0 {
        sqlx::query("UPDATE collections SET updated_at = ? WHERE id = ?")
            .bind(now)
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(WorksOutcome::Done(changed))
}

/// The works of a folder the viewer may read, as a page. A normal folder lists its works in its own
/// order if it is a reading list (unless `sort` is given), else by title; the works the viewer
/// hid are listed too, marked. A smart folder evaluates its filter for the viewer, hidden works
/// left out unless `include_hidden`.
pub async fn works(
    db: &Db,
    access: &Access,
    folder: &Collection,
    sort: Option<Sort>,
    include_hidden: bool,
    limit: i64,
    offset: i64,
) -> Result<WorkPage> {
    if folder.is_smart() {
        let expr = folder
            .filter_json
            .as_deref()
            .map(Filter::parse)
            .transpose()
            .map_err(|e| Error::Invalid(format!("The folder's filter is no longer valid: {e}")))?;
        let filter = WorkFilter {
            expr,
            include_hidden,
            sort,
            ..WorkFilter::default()
        };
        return crate::works::search(db, access, &filter, limit, offset).await;
    }
    let sort = sort.or_else(|| {
        folder.ordered.then_some(Sort {
            key: SortKey::Collection,
            reverse: false,
        })
    });
    let filter = WorkFilter {
        include_hidden: true,
        sort,
        ..WorkFilter::default()
    };
    let extra = Extra {
        collection_id: Some(folder.id),
        ..Extra::default()
    };
    crate::works::search_ext(db, access, &filter, &extra, limit, offset).await
}

/// A `collection_works` row in the changes feed.
#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct MemberChange {
    pub collection_id: i64,
    pub work_id: i64,
    pub position: i64,
    pub added_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
}

/// The viewer's own folders changed at or after `since` (tombstones included), oldest change first.
pub async fn changed_since(db: &Db, user_id: i64, since: i64) -> Result<Vec<Collection>> {
    let rows = sqlx::query_as(
        "SELECT * FROM collections WHERE user_id = ? AND updated_at >= ? ORDER BY updated_at, id",
    )
    .bind(user_id)
    .bind(since)
    .fetch_all(db.pool())
    .await?;
    Ok(rows)
}

/// The works added to or removed from the viewer's own folders at or after `since`
/// (tombstones included), for works they may see.
pub async fn members_changed_since(
    db: &Db,
    access: &Access,
    since: i64,
) -> Result<Vec<MemberChange>> {
    let rows = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT cw.collection_id, cw.work_id, cw.position, cw.added_at, cw.updated_at, cw.deleted_at
         FROM collection_works cw
         JOIN collections c ON c.id = cw.collection_id
         JOIN works w ON w.id = cw.work_id
         WHERE c.user_id = ? AND cw.updated_at >= ? AND {}
         ORDER BY cw.updated_at, cw.collection_id, cw.work_id",
        access.work_cond("w")
    )))
    .bind(access.user_id)
    .bind(since)
    .fetch_all(db.pool())
    .await?;
    Ok(rows)
}
