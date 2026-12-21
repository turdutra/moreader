//! Linking the formats of one book (ADR 0006, amendment "linking by title"): which work a new
//! item joins when no ISBN or ASIN says so, the one-off pass that merges the works that should
//! have been one, and the records of what a person split apart. The comparison rules are
//! [`domain::link`]; this module adds what needs the database:
//!
//! - **Comics** are never linked (they have their own series and volumes).
//! - **Who may see them**: two works are only linked when the same users may use the libraries
//!   of both, so linking never shows anybody the metadata of a book they could not see.
//! - **Splits** are remembered (`unlinked_works`, `unlinked_files`) and never undone.
//! - **Ambiguity**: a new item that could join two works joins neither; a group of look-alikes
//!   is only merged when every one of them matches every other.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use domain::link::{BookKey, accents, fold, lookup_keys};
use sqlx::{FromRow, Sqlite, Transaction};

use crate::works::{NewWork, Work, string_array_json};
use crate::{ContributorRole, Db, Result, covers, edit};

/// The name of the one-off pass in `pending_tasks` (migration 0015).
const TASK: &str = "link_works";

/// One pass at a time (the startup one and an admin's).
static PASS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// What [`link_duplicates`] did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LinkReport {
    /// Works that were merged into another one (and are gone).
    pub merged: u64,
    /// Groups of look-alike works left as they are: not every one of them matches every other,
    /// a person split them, both were edited by hand, or somebody reviewed them differently.
    pub kept_apart: u64,
}

/// Which users each library is limited to. Two libraries with the same entry are visible to the
/// same people (users with access to every library, and admins, see both anyway).
struct Audiences(HashMap<i64, BTreeSet<i64>>);

impl Audiences {
    async fn load(db: &Db) -> Result<Self> {
        let rows: Vec<(i64, i64)> = sqlx::query_as(
            "SELECT ul.library_id, ul.user_id FROM user_libraries ul
             JOIN users u ON u.id = ul.user_id
             WHERE u.library_access = 'some' AND u.role <> 'admin'",
        )
        .fetch_all(db.pool())
        .await?;
        let mut map: HashMap<i64, BTreeSet<i64>> = HashMap::new();
        for (library, user) in rows {
            map.entry(library).or_default().insert(user);
        }
        Ok(Self(map))
    }

    fn same(&self, a: i64, b: i64) -> bool {
        self.0.get(&a) == self.0.get(&b)
    }
}

/// The part of a work that linking compares.
#[derive(Debug, FromRow)]
struct Row {
    id: i64,
    title: String,
    subtitle: Option<String>,
    series_index: Option<f64>,
    volume_number: Option<f64>,
    chapter_number: Option<f64>,
}

impl Row {
    fn key(&self, authors: &[String]) -> BookKey {
        BookKey::new(
            &self.title,
            self.subtitle.as_deref(),
            authors.iter().map(String::as_str),
        )
        .numbered(self.series_index, self.volume_number, self.chapter_number)
    }
}

const ROW_COLUMNS: &str =
    "w.id, w.title, w.subtitle, w.series_index, w.volume_number, w.chapter_number";

/// SQL: the work `w` has items, none of them a comic.
const LINKABLE: &str = "EXISTS (SELECT 1 FROM items i WHERE i.work_id = w.id)
     AND NOT EXISTS (SELECT 1 FROM items c WHERE c.work_id = w.id AND c.kind = 'comic')";

fn json_ids(ids: impl IntoIterator<Item = i64>) -> String {
    let ids: Vec<i64> = ids.into_iter().collect();
    serde_json::to_string(&ids).unwrap_or_else(|_| "[]".to_owned())
}

fn json_texts(texts: &[String]) -> String {
    serde_json::to_string(texts).unwrap_or_else(|_| "[]".to_owned())
}

/// The author credits of each of the works.
async fn authors_of(db: &Db, ids: &str) -> Result<HashMap<i64, Vec<String>>> {
    let rows: Vec<(i64, String)> = sqlx::query_as(
        "SELECT wa.work_id, a.name FROM work_authors wa JOIN authors a ON a.id = wa.author_id
         WHERE wa.role = 'author' AND wa.work_id IN (SELECT value FROM json_each(?))
         ORDER BY wa.work_id, wa.position",
    )
    .bind(ids)
    .fetch_all(db.pool())
    .await?;
    let mut map: HashMap<i64, Vec<String>> = HashMap::new();
    for (work, name) in rows {
        map.entry(work).or_default().push(name);
    }
    Ok(map)
}

/// The libraries holding items of each of the works.
async fn libraries_of(db: &Db, ids: &str) -> Result<HashMap<i64, Vec<i64>>> {
    let rows: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT DISTINCT work_id, library_id FROM items
         WHERE work_id IN (SELECT value FROM json_each(?))",
    )
    .bind(ids)
    .fetch_all(db.pool())
    .await?;
    let mut map: HashMap<i64, Vec<i64>> = HashMap::new();
    for (work, library) in rows {
        map.entry(work).or_default().push(library);
    }
    Ok(map)
}

/// The work with this ISBN or ASIN, like [`crate::works::find_by_identifiers`], leaving out the
/// works that a file of `fingerprints` was split from.
pub async fn find_by_identifiers(
    db: &Db,
    isbn: Option<&str>,
    asin: Option<&str>,
    fingerprints: &[String],
) -> Result<Option<i64>> {
    let id = sqlx::query_scalar(
        "SELECT id FROM works
         WHERE ((?1 IS NOT NULL AND isbn = ?1) OR (?2 IS NOT NULL AND asin = ?2))
           AND id NOT IN (SELECT work_id FROM unlinked_files
                          WHERE fingerprint IN (SELECT value FROM json_each(?3)))
         ORDER BY id LIMIT 1",
    )
    .bind(isbn)
    .bind(asin)
    .bind(json_texts(fingerprints))
    .fetch_optional(db.pool())
    .await?;
    Ok(id)
}

/// The work a new (not comic) item of `library_id`, described by `new`, is another format of:
/// the only one that matches by title and author. `None` when there is none, or more than one.
/// `fingerprints` are those of the item's files.
pub async fn find_same_book(
    db: &Db,
    library_id: i64,
    new: &NewWork,
    fingerprints: &[String],
) -> Result<Option<i64>> {
    let wanted = BookKey::new(
        &new.title,
        new.subtitle.as_deref(),
        new.authors
            .iter()
            .filter(|a| a.role == ContributorRole::Author)
            .map(|a| a.name.as_str()),
    )
    .numbered(new.series_index, new.volume_number, new.chapter_number);
    if !wanted.is_linkable() {
        return Ok(None);
    }
    let rows: Vec<Row> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {ROW_COLUMNS} FROM works w
         WHERE w.title_key IN (SELECT value FROM json_each(?1)) AND {LINKABLE}
           AND w.id NOT IN (SELECT work_id FROM unlinked_files
                            WHERE fingerprint IN (SELECT value FROM json_each(?2)))"
    )))
    .bind(json_texts(&lookup_keys(
        &new.title,
        new.subtitle.as_deref(),
    )))
    .bind(json_texts(fingerprints))
    .fetch_all(db.pool())
    .await?;
    if rows.is_empty() {
        return Ok(None);
    }
    let ids = json_ids(rows.iter().map(|r| r.id));
    let authors = authors_of(db, &ids).await?;
    let libraries = libraries_of(db, &ids).await?;
    let audiences = Audiences::load(db).await?;
    let mut found = None;
    for row in &rows {
        let key = row.key(authors.get(&row.id).map_or(&[][..], Vec::as_slice));
        let visible_alike = libraries
            .get(&row.id)
            .is_some_and(|l| l.iter().all(|l| audiences.same(*l, library_id)));
        if wanted.same_book(&key) && visible_alike && found.replace(row.id).is_some() {
            return Ok(None); // two candidates: a person decides
        }
    }
    Ok(found)
}

/// How strict a stored age rating is: unrated, then the scale, then text nobody can read.
fn strictness(rating: Option<&str>) -> u16 {
    match rating.map(domain::age::parse) {
        None | Some(domain::age::AgeRating::Unrated) => 0,
        Some(domain::age::AgeRating::Rated { rank, .. }) => u16::from(rank) + 1,
        Some(domain::age::AgeRating::Unrecognised) => u16::MAX,
    }
}

/// What a work that another format joins may take from it.
#[derive(Debug)]
pub struct Donor<'a> {
    /// Its metadata. `series_id` wins over `series_name`.
    pub work: &'a NewWork,
    pub series_name: Option<&'a str>,
    pub published_year: Option<i64>,
}

/// Give work `into` what it lacks and `donor` has: empty fields, narrators and translators, a
/// better accented spelling of the same title, and the stricter of the two age ratings (linking
/// must never open a restricted book to anybody). Fields a person locked stay as they are.
pub async fn absorb(db: &Db, into: i64, donor: &Donor<'_>, now: i64) -> Result<()> {
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    absorb_tx(&mut tx, into, donor, now).await?;
    tx.commit().await?;
    Ok(())
}

async fn absorb_tx(
    tx: &mut Transaction<'_, Sqlite>,
    into: i64,
    donor: &Donor<'_>,
    now: i64,
) -> Result<()> {
    let Some(mut work): Option<Work> = sqlx::query_as("SELECT * FROM works WHERE id = ?")
        .bind(into)
        .fetch_optional(&mut **tx)
        .await?
    else {
        return Ok(());
    };
    let before = work.clone();
    let locked = work.locked();
    let free = |field: &str| !locked.iter().any(|l| l == field);
    let new = donor.work;

    if free("title")
        && fold(&new.title) == fold(&work.title)
        && accents(&new.title) > accents(&work.title)
    {
        work.title.clone_from(&new.title);
    }
    let fill = |field: &str, into: &mut Option<String>, from: &Option<String>| {
        if into.is_none() && free(field) {
            into.clone_from(from);
        }
    };
    fill("subtitle", &mut work.subtitle, &new.subtitle);
    fill("description", &mut work.description, &new.description);
    fill("language", &mut work.language, &new.language);
    fill("isbn", &mut work.isbn, &new.isbn);
    fill("asin", &mut work.asin, &new.asin);
    if work.published_year.is_none() && free("published_year") {
        work.published_year = donor.published_year;
    }
    if work.series_id.is_none() && free("series") {
        work.series_id = match (new.series_id, donor.series_name) {
            (Some(id), _) => Some(id),
            (None, Some(name)) => Some(edit::series_get_or_create_tx(tx, name).await?),
            (None, None) => None,
        };
        if work.series_id.is_some() {
            work.series_index = new.series_index;
        }
    }
    let (rating, _) = domain::age::for_storage(new.age_rating.as_deref());
    if strictness(rating.as_deref()) > strictness(work.age_rating.as_deref()) {
        work.age_rating = rating;
    }
    if work.genre_list().is_empty() {
        work.genres = string_array_json(&new.genres);
    }
    if work.tag_list().is_empty() {
        work.tags = string_array_json(&new.tags);
    }

    let mut changed = work != before;
    if changed {
        sqlx::query(
            "UPDATE works SET title = ?, subtitle = ?, description = ?, series_id = ?,
                 series_index = ?, language = ?, isbn = ?, asin = ?, published_year = ?,
                 age_rating = ?, genres = ?, tags = ? WHERE id = ?",
        )
        .bind(&work.title)
        .bind(&work.subtitle)
        .bind(&work.description)
        .bind(work.series_id)
        .bind(work.series_index)
        .bind(&work.language)
        .bind(&work.isbn)
        .bind(&work.asin)
        .bind(work.published_year)
        .bind(&work.age_rating)
        .bind(&work.genres)
        .bind(&work.tags)
        .bind(into)
        .execute(&mut **tx)
        .await?;
    }

    for (role, lock) in [
        (ContributorRole::Narrator, "narrators"),
        (ContributorRole::Translator, "translators"),
    ] {
        let names: Vec<String> = new
            .authors
            .iter()
            .filter(|a| a.role == role)
            .map(|a| a.name.clone())
            .collect();
        if names.is_empty() || !free(lock) {
            continue;
        }
        let has_some: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM work_authors WHERE work_id = ? AND role = ?)",
        )
        .bind(into)
        .bind(role.as_str())
        .fetch_one(&mut **tx)
        .await?;
        if !has_some {
            edit::replace_credits_tx(tx, into, role, &names).await?;
            changed = true;
        }
    }
    if changed {
        sqlx::query("UPDATE works SET updated_at = ? WHERE id = ?")
            .bind(now)
            .bind(into)
            .execute(&mut **tx)
            .await?;
    }
    Ok(())
}

/// A person split `item` off work `old` into work `new` (call once the item has moved): the two
/// works are never merged automatically, and neither side's files join the other again.
pub(crate) async fn record_split_tx(
    tx: &mut Transaction<'_, Sqlite>,
    item: i64,
    old: i64,
    new: i64,
) -> Result<()> {
    sqlx::query("INSERT OR IGNORE INTO unlinked_works VALUES (MIN(?1, ?2), MAX(?1, ?2))")
        .bind(old)
        .bind(new)
        .execute(&mut **tx)
        .await?;
    // What the old work was split from, the new one is split from too.
    copy_pairs_tx(tx, old, new).await?;
    sqlx::query(
        "INSERT OR IGNORE INTO unlinked_files
         SELECT fingerprint, ?2 FROM item_files WHERE item_id = ?1",
    )
    .bind(item)
    .bind(old)
    .execute(&mut **tx)
    .await?;
    sqlx::query(
        "INSERT OR IGNORE INTO unlinked_files
         SELECT f.fingerprint, ?2 FROM item_files f JOIN items i ON i.id = f.item_id
         WHERE i.work_id = ?1",
    )
    .bind(old)
    .bind(new)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Give work `to` the split records of work `from` (but none with itself).
async fn copy_pairs_tx(tx: &mut Transaction<'_, Sqlite>, from: i64, to: i64) -> Result<()> {
    sqlx::query(
        "INSERT OR IGNORE INTO unlinked_works
         SELECT MIN(o, ?2), MAX(o, ?2) FROM
             (SELECT CASE WHEN work_id = ?1 THEN other_id ELSE work_id END AS o
              FROM unlinked_works WHERE work_id = ?1 OR other_id = ?1)
         WHERE o <> ?2 AND o <> ?1",
    )
    .bind(from)
    .bind(to)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Work `old` is being merged into `into` by hand or by the pass (its items have moved): the
/// split records follow, and what the merge joins again is no longer kept apart.
pub(crate) async fn repoint_splits_tx(
    tx: &mut Transaction<'_, Sqlite>,
    old: i64,
    into: i64,
) -> Result<()> {
    copy_pairs_tx(tx, old, into).await?;
    sqlx::query(
        "INSERT OR IGNORE INTO unlinked_files
         SELECT fingerprint, ?2 FROM unlinked_files WHERE work_id = ?1",
    )
    .bind(old)
    .bind(into)
    .execute(&mut **tx)
    .await?;
    sqlx::query(
        "DELETE FROM unlinked_files WHERE work_id = ?1 AND fingerprint IN
             (SELECT f.fingerprint FROM item_files f JOIN items i ON i.id = f.item_id
              WHERE i.work_id = ?1)",
    )
    .bind(into)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// What decides which of two merged works survives (bigger is better).
#[derive(Debug, FromRow)]
struct Weight {
    edited: bool,
    /// Cover, provider match and description.
    main: i64,
    /// The other metadata.
    other: i64,
    title: String,
}

async fn weight(db: &Db, id: i64) -> Result<Weight> {
    let weight = sqlx::query_as(
        "SELECT w.locked_fields <> '[]' AS edited,
             EXISTS (SELECT 1 FROM covers c WHERE c.work_id = w.id)
             + EXISTS (SELECT 1 FROM work_match m WHERE m.work_id = w.id
                       AND m.state IN ('auto_matched', 'confirmed'))
             + (w.description IS NOT NULL) AS main,
             (w.subtitle IS NOT NULL) + (w.series_id IS NOT NULL) + (w.language IS NOT NULL)
             + (w.isbn IS NOT NULL) + (w.asin IS NOT NULL) + (w.published_year IS NOT NULL) AS other,
             w.title
         FROM works w WHERE w.id = ?",
    )
    .bind(id)
    .fetch_one(db.pool())
    .await?;
    Ok(weight)
}

/// Whether merging the two would throw something of a person's away: both were edited by hand
/// (only one set of edits could stay), somebody wrote two different reviews, or a person split
/// them.
async fn kept_apart(db: &Db, a: i64, b: i64) -> Result<bool> {
    let apart = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM unlinked_works
                        WHERE work_id = MIN(?1, ?2) AND other_id = MAX(?1, ?2))
             OR (SELECT COUNT(*) FROM works WHERE id IN (?1, ?2) AND locked_fields <> '[]') = 2
             OR EXISTS (SELECT 1 FROM reviews x JOIN reviews y ON y.user_id = x.user_id
                        WHERE x.work_id = ?1 AND y.work_id = ?2
                          AND x.deleted_at IS NULL AND y.deleted_at IS NULL
                          AND x.body <> '' AND y.body <> '' AND x.body <> y.body)",
    )
    .bind(a)
    .bind(b)
    .fetch_one(db.pool())
    .await?;
    Ok(apart)
}

/// The groups of works that match each other by title and author.
async fn groups(db: &Db) -> Result<(Vec<Vec<i64>>, HashMap<(i64, i64), bool>)> {
    let rows: Vec<Row> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {ROW_COLUMNS} FROM works w WHERE {LINKABLE} ORDER BY w.id"
    )))
    .fetch_all(db.pool())
    .await?;
    let keys: Vec<(i64, Option<String>)> =
        sqlx::query_as("SELECT id, title_key FROM works WHERE title_key IS NOT NULL")
            .fetch_all(db.pool())
            .await?;
    let mut indexed: HashMap<String, Vec<i64>> = HashMap::new();
    for (id, key) in keys {
        if let Some(key) = key {
            indexed.entry(key).or_default().push(id);
        }
    }
    let by_id: HashMap<i64, &Row> = rows.iter().map(|r| (r.id, r)).collect();
    let mut pairs = BTreeSet::new();
    for row in &rows {
        for key in lookup_keys(&row.title, row.subtitle.as_deref()) {
            for &other in indexed.get(&key).into_iter().flatten() {
                if other != row.id && by_id.contains_key(&other) {
                    pairs.insert((row.id.min(other), row.id.max(other)));
                }
            }
        }
    }
    let ids = json_ids(
        pairs
            .iter()
            .flat_map(|&(a, b)| [a, b])
            .collect::<BTreeSet<_>>(),
    );
    let authors = authors_of(db, &ids).await?;
    let libraries = libraries_of(db, &ids).await?;
    let audiences = Audiences::load(db).await?;
    let key_of = |id: i64| by_id[&id].key(authors.get(&id).map_or(&[][..], Vec::as_slice));
    let audience_alike = |a: i64, b: i64| {
        let all = |id| libraries.get(&id).into_iter().flatten();
        all(a).all(|&x| all(b).all(|&y| audiences.same(x, y)))
    };

    // The matching pairs, and the connected groups they form.
    let mut matching = HashMap::new();
    let mut parent: BTreeMap<i64, i64> = BTreeMap::new();
    fn root(parent: &BTreeMap<i64, i64>, mut id: i64) -> i64 {
        while let Some(&up) = parent.get(&id) {
            id = up;
        }
        id
    }
    let mut linked = BTreeSet::new();
    for (a, b) in pairs {
        if key_of(a).same_book(&key_of(b)) && audience_alike(a, b) {
            matching.insert((a, b), true);
            linked.extend([a, b]);
            let (ra, rb) = (root(&parent, a), root(&parent, b));
            if ra != rb {
                parent.insert(ra.max(rb), ra.min(rb));
            }
        }
    }
    let mut groups: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
    for id in linked {
        groups.entry(root(&parent, id)).or_default().push(id);
    }
    Ok((groups.into_values().collect(), matching))
}

/// Merge the works that are one book by title and author. Safe to repeat: what is left after
/// one pass is left alone by the next, unless something changed. `config_dir` holds the cover
/// files; the surviving work gets a cover if any of them had one.
///
/// The work with more metadata (cover, provider match, description, then the rest) survives,
/// one edited by hand before all others; it is given what it lacks ([`absorb`]), and every
/// user's reviews, reads and folders move as in a merge by hand ([`edit::merge_works`]).
pub async fn link_duplicates(db: &Db, config_dir: &Path, now: i64) -> Result<LinkReport> {
    let _one_at_a_time = PASS.lock().await;
    let mut report = LinkReport::default();
    let (groups, matching) = groups(db).await?;
    'group: for group in groups {
        for (i, &a) in group.iter().enumerate() {
            for &b in &group[i + 1..] {
                if !matching.contains_key(&(a.min(b), a.max(b))) || kept_apart(db, a, b).await? {
                    report.kept_apart += 1;
                    continue 'group;
                }
            }
        }
        let mut weighed = Vec::with_capacity(group.len());
        for id in group {
            weighed.push((weight(db, id).await?, id));
        }
        // Best first; of equals, the oldest.
        weighed.sort_by_key(|(w, id)| {
            (
                std::cmp::Reverse((w.edited, w.main, w.other, accents(&w.title))),
                *id,
            )
        });
        let into = weighed[0].1;
        for &(_, from) in &weighed[1..] {
            merge_pair(db, config_dir, into, from, now).await?;
            report.merged += 1;
        }
    }
    Ok(report)
}

async fn merge_pair(db: &Db, config_dir: &Path, into: i64, from: i64, now: i64) -> Result<()> {
    if covers::get(db, into).await?.is_none() {
        covers::copy_cover(db, config_dir, from, into).await?;
    }
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    let donor: Option<Work> = sqlx::query_as("SELECT * FROM works WHERE id = ?")
        .bind(from)
        .fetch_optional(&mut *tx)
        .await?;
    let Some(donor) = donor else { return Ok(()) };
    let credits: Vec<(String, String)> = sqlx::query_as(
        "SELECT a.name, wa.role FROM work_authors wa JOIN authors a ON a.id = wa.author_id
         WHERE wa.work_id = ? ORDER BY wa.position",
    )
    .bind(from)
    .fetch_all(&mut *tx)
    .await?;
    let new = NewWork {
        title: donor.title.clone(),
        subtitle: donor.subtitle.clone(),
        description: donor.description.clone(),
        series_id: donor.series_id,
        series_index: donor.series_index,
        language: donor.language.clone(),
        isbn: donor.isbn.clone(),
        asin: donor.asin.clone(),
        age_rating: donor.age_rating.clone(),
        genres: donor.genre_list(),
        tags: donor.tag_list(),
        authors: credits
            .into_iter()
            .filter_map(|(name, role)| {
                Some(crate::works::NewContributor::new(name, role.parse().ok()?))
            })
            .collect(),
        ..NewWork::default()
    };
    let donor = Donor {
        work: &new,
        series_name: None,
        published_year: donor.published_year,
    };
    absorb_tx(&mut tx, into, &donor, now).await?;
    edit::merge_works_tx(&mut tx, into, &[from], now).await?;
    tx.commit().await?;
    covers::remove_cover_files(config_dir, from).await;
    Ok(())
}

/// Whether the one-off pass that migration 0015 asked for still has to run.
pub async fn pass_pending(db: &Db) -> Result<bool> {
    let pending = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pending_tasks WHERE name = ?)")
        .bind(TASK)
        .fetch_one(db.pool())
        .await?;
    Ok(pending)
}

/// Run the one-off pass if it has not run yet (`None` then), and remember that it did. One that
/// is interrupted runs again at the next start.
pub async fn run_pending_pass(db: &Db, config_dir: &Path, now: i64) -> Result<Option<LinkReport>> {
    if !pass_pending(db).await? {
        return Ok(None);
    }
    let report = link_duplicates(db, config_dir, now).await?;
    sqlx::query("DELETE FROM pending_tasks WHERE name = ?")
        .bind(TASK)
        .execute(db.pool())
        .await?;
    Ok(Some(report))
}
