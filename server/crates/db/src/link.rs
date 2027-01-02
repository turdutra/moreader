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
//! - **Nothing of a person's is lost** to the pass: works that a user rated or reviewed
//!   differently stay apart.
//! - **Gone works** (ADR 0023: purged, but somebody keeps something on them) can be joined again
//!   by a new item, under the same rules, judged by the libraries and kinds their files had. A
//!   work that still has files comes first. The pass leaves gone works alone.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use domain::link::{BookKey, accents, fold, lookup_keys};
use sqlx::{FromRow, Sqlite, SqliteConnection, Transaction};

use crate::works::{NewWork, Work};
use crate::{ContributorRole, Db, ItemKind, Result, covers, edit};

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
    /// a person split them, both were edited by hand, somebody rated or reviewed them
    /// differently, or a merge failed (logged).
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

    /// Whether everybody who may see one of the libraries of `a` may see those of `b`, and
    /// the other way round.
    fn all_same(&self, a: &[i64], b: &[i64]) -> bool {
        a.iter().all(|&x| b.iter().all(|&y| self.same(x, y)))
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
    isbn: Option<String>,
    asin: Option<String>,
}

impl Row {
    fn key(&self, authors: &[String]) -> BookKey {
        BookKey::new(
            &self.title,
            self.subtitle.as_deref(),
            authors.iter().map(String::as_str),
        )
        .numbered(self.series_index, self.volume_number, self.chapter_number)
        .identified(self.isbn.as_deref(), self.asin.as_deref())
    }
}

const ROW_COLUMNS: &str = "w.id, w.title, w.subtitle, w.series_index, w.volume_number,
     w.chapter_number, w.isbn, w.asin";

/// SQL: the work `w` has items, none of them a comic.
const LINKABLE: &str = "EXISTS (SELECT 1 FROM items i WHERE i.work_id = w.id)
     AND NOT EXISTS (SELECT 1 FROM items c WHERE c.work_id = w.id AND c.kind = 'comic')";

/// [`LINKABLE`] for a gone work, which has no items: what they were is remembered. Without that
/// (it could have been a comic) it is not joined by title.
const GONE_LINKABLE: &str = "w.gone_at IS NOT NULL AND w.imported_by IS NULL
     AND EXISTS (SELECT 1 FROM gone_work_kinds g WHERE g.work_id = w.id)
     AND NOT EXISTS (SELECT 1 FROM gone_work_kinds g WHERE g.work_id = w.id AND g.kind = 'comic')";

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

/// Where each of the works has items, and of which kinds; for a gone work, where and what they
/// were.
#[derive(Default)]
struct Holdings {
    libraries: HashMap<i64, Vec<i64>>,
    kinds: HashMap<i64, Vec<ItemKind>>,
}

impl Holdings {
    async fn load(db: &Db, ids: &str) -> Result<Self> {
        // Library 0 stands for "all of its libraries have been deleted since": nobody who is
        // limited to some libraries is granted it, so such a book only joins a library that
        // nobody is limited to.
        let rows: Vec<(i64, i64, Option<String>)> = sqlx::query_as(
            "SELECT DISTINCT work_id, library_id, kind FROM items
             WHERE work_id IN (SELECT value FROM json_each(?1))
             UNION ALL
             SELECT w.id, COALESCE(l.library_id, 0), k.kind FROM works w
             LEFT JOIN gone_work_libraries l ON l.work_id = w.id
             LEFT JOIN gone_work_kinds k ON k.work_id = w.id
             WHERE w.gone_at IS NOT NULL AND w.id IN (SELECT value FROM json_each(?1))",
        )
        .bind(ids)
        .fetch_all(db.pool())
        .await?;
        let mut holdings = Self::default();
        for (work, library, kind) in rows {
            let libraries = holdings.libraries.entry(work).or_default();
            if !libraries.contains(&library) {
                libraries.push(library);
            }
            if let Some(Ok(kind)) = kind.map(|k| k.parse()) {
                holdings.kinds.entry(work).or_default().push(kind);
            }
        }
        Ok(holdings)
    }

    fn libraries(&self, work: i64) -> &[i64] {
        self.libraries.get(&work).map_or(&[], Vec::as_slice)
    }

    fn kinds(&self, work: i64) -> impl Iterator<Item = ItemKind> {
        self.kinds.get(&work).into_iter().flatten().copied()
    }
}

/// The work with this ISBN or ASIN, like [`crate::works::find_by_identifiers`], leaving out the
/// works that a file of `fingerprints` was split from. A gone work, or one in the trash, only when
/// no other has it.
pub async fn find_by_identifiers(
    db: &Db,
    isbn: Option<&str>,
    asin: Option<&str>,
    fingerprints: &[String],
) -> Result<Option<i64>> {
    let id = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT id FROM works
         WHERE ((?1 IS NOT NULL AND isbn = ?1) OR (?2 IS NOT NULL AND asin = ?2))
           AND imported_by IS NULL
           AND id NOT IN (SELECT work_id FROM unlinked_files
                          WHERE fingerprint IN (SELECT value FROM json_each(?3)))
         ORDER BY {}, id LIMIT 1",
        crate::access::gone_sql("works")
    )))
    .bind(isbn)
    .bind(asin)
    .bind(json_texts(fingerprints))
    .fetch_optional(db.pool())
    .await?;
    Ok(id)
}

/// The work a new (not comic) item of `library_id` and `kind`, described by `new`, is another
/// format of:
/// the only one that matches by title and author. `None` when there is none, or more than one.
/// Gone works are looked at only when no other work matches: then the only gone one that does.
/// `fingerprints` are those of the item's files.
pub async fn find_same_book(
    db: &Db,
    library_id: i64,
    kind: ItemKind,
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
    .numbered(new.series_index, new.volume_number, new.chapter_number)
    .identified(new.isbn.as_deref(), new.asin.as_deref())
    .in_formats([kind]);
    if !wanted.is_linkable() {
        return Ok(None);
    }
    let keys = json_texts(&lookup_keys(&new.title, new.subtitle.as_deref()));
    let fingerprints = json_texts(fingerprints);
    let audiences = Audiences::load(db).await?;
    for which in [LINKABLE, GONE_LINKABLE] {
        let rows: Vec<Row> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT {ROW_COLUMNS} FROM works w
             WHERE w.title_key IN (SELECT value FROM json_each(?1)) AND {which}
               AND w.id NOT IN (SELECT work_id FROM unlinked_files
                                WHERE fingerprint IN (SELECT value FROM json_each(?2)))"
        )))
        .bind(&keys)
        .bind(&fingerprints)
        .fetch_all(db.pool())
        .await?;
        if rows.is_empty() {
            continue;
        }
        let ids = json_ids(rows.iter().map(|r| r.id));
        let authors = authors_of(db, &ids).await?;
        let holdings = Holdings::load(db, &ids).await?;
        let mut found = None;
        for row in &rows {
            let key = row
                .key(authors.get(&row.id).map_or(&[][..], Vec::as_slice))
                .in_formats(holdings.kinds(row.id));
            let visible_alike = audiences.all_same(holdings.libraries(row.id), &[library_id]);
            if wanted.same_book(&key) && visible_alike && found.replace(row.id).is_some() {
                return Ok(None); // two candidates: a person decides
            }
        }
        if found.is_some() {
            return Ok(found);
        }
    }
    Ok(None)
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

/// An item of `library_id`, described by `donor`, joins work `into`: give the work what it lacks
/// (empty fields, narrators and translators, a better accented spelling of the same title) and
/// the stricter of the two age ratings (linking must never open a restricted book to anybody).
/// Fields a person locked stay as they are.
///
/// An identifier can link libraries that different users may see. Then only the identifiers and
/// the age rating are taken: nothing of the new item becomes visible to anybody new.
pub async fn absorb(
    db: &Db,
    into: i64,
    library_id: i64,
    donor: &Donor<'_>,
    now: i64,
) -> Result<()> {
    let holdings = Holdings::load(db, &json_ids([into])).await?;
    let alike = Audiences::load(db)
        .await?
        .all_same(holdings.libraries(into), &[library_id]);
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    absorb_tx(&mut tx, into, donor, alike, now).await?;
    tx.commit().await?;
    Ok(())
}

async fn absorb_tx(
    tx: &mut Transaction<'_, Sqlite>,
    into: i64,
    donor: &Donor<'_>,
    everything: bool,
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
    let new = donor.work;

    fill_identifiers_and_age(&mut work, new, &locked);
    if everything {
        fill_metadata(tx, &mut work, donor, &locked).await?;
    }

    let mut changed = work != before;
    if changed {
        sqlx::query(
            "UPDATE works SET title = ?, subtitle = ?, description = ?, series_id = ?,
                 series_index = ?, language = ?, isbn = ?, asin = ?, published_year = ?,
                 age_rating = ? WHERE id = ?",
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
        .bind(into)
        .execute(&mut **tx)
        .await?;
    }

    if everything {
        let terms: Vec<String> = new.genres.iter().chain(&new.tags).cloned().collect();
        crate::genres::add_file_terms(tx, into, &terms).await?;
        crate::genres::recompute(tx, into, now).await?;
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
        if names.is_empty() || !everything || locked.iter().any(|l| l == lock) {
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

/// The identifiers the work lacks and the stricter age rating.
fn fill_identifiers_and_age(work: &mut Work, new: &NewWork, locked: &[String]) {
    let free = |field: &str| !locked.iter().any(|l| l == field);
    if work.isbn.is_none() && free("isbn") {
        work.isbn.clone_from(&new.isbn);
    }
    if work.asin.is_none() && free("asin") {
        work.asin.clone_from(&new.asin);
    }
    let (rating, _) = domain::age::for_storage(new.age_rating.as_deref());
    if strictness(rating.as_deref()) > strictness(work.age_rating.as_deref()) {
        work.age_rating = rating;
    }
}

/// The descriptive metadata the work lacks.
async fn fill_metadata(
    tx: &mut Transaction<'_, Sqlite>,
    work: &mut Work,
    donor: &Donor<'_>,
    locked: &[String],
) -> Result<()> {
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
    // What the merged book was said to differ from, the book it is now differs from too. The
    // pairs of `old` go with it when it is deleted.
    sqlx::query(
        "INSERT OR IGNORE INTO different_works
         SELECT MIN(o, ?2), MAX(o, ?2) FROM
             (SELECT CASE WHEN work_id = ?1 THEN other_id ELSE work_id END AS o
              FROM different_works WHERE work_id = ?1 OR other_id = ?1)
         WHERE o <> ?2",
    )
    .bind(old)
    .bind(into)
    .execute(&mut **tx)
    .await?;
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

/// Whether merging the two would throw something of a person's away: a person split them or said
/// they are different, both
/// were edited by hand (only one set of edits could stay), or one user rated or reviewed both and
/// only one of the two could stay. They can stay as one without loss when the rating is the same
/// and the texts are the same or only one has any.
async fn kept_apart(conn: &mut SqliteConnection, a: i64, b: i64) -> Result<bool> {
    let apart = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM unlinked_works
                        WHERE work_id = MIN(?1, ?2) AND other_id = MAX(?1, ?2))
             OR EXISTS (SELECT 1 FROM different_works
                        WHERE work_id = MIN(?1, ?2) AND other_id = MAX(?1, ?2))
             OR (SELECT COUNT(*) FROM works WHERE id IN (?1, ?2) AND locked_fields <> '[]') = 2
             OR EXISTS (SELECT 1 FROM reviews x JOIN reviews y ON y.user_id = x.user_id
                        WHERE x.work_id = ?1 AND y.work_id = ?2
                          AND x.deleted_at IS NULL AND y.deleted_at IS NULL
                          AND (x.rating_half_stars IS NOT y.rating_half_stars
                               OR (x.body <> y.body AND x.body <> '' AND y.body <> '')))",
    )
    .bind(a)
    .bind(b)
    .fetch_one(conn)
    .await?;
    Ok(apart)
}

/// Of a user's two reviews that may become one ([`kept_apart`] said so), give the text to the
/// one on `to` if only the one on `from` has it: the merge keeps one row, and either may be it.
async fn share_review_text(
    conn: &mut SqliteConnection,
    from: i64,
    to: i64,
    now: i64,
) -> Result<()> {
    sqlx::query(
        "UPDATE reviews SET updated_at = ?3, body =
             (SELECT o.body FROM reviews o WHERE o.user_id = reviews.user_id AND o.work_id = ?1)
         WHERE work_id = ?2 AND deleted_at IS NULL AND body = '' AND EXISTS
             (SELECT 1 FROM reviews o WHERE o.user_id = reviews.user_id AND o.work_id = ?1
              AND o.deleted_at IS NULL AND o.body <> '')",
    )
    .bind(from)
    .bind(to)
    .bind(now)
    .execute(conn)
    .await?;
    Ok(())
}

/// Of these pairs of works, those that linking would join by itself: the same book by its rules,
/// visible to the same users, and nothing a person did keeps them apart.
pub(crate) async fn would_join(db: &Db, pairs: &[(i64, i64)]) -> Result<BTreeSet<(i64, i64)>> {
    let mut joined = BTreeSet::new();
    if pairs.is_empty() {
        return Ok(joined);
    }
    let ids = json_ids(pairs.iter().flat_map(|&(a, b)| [a, b]));
    let rows: Vec<Row> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {ROW_COLUMNS} FROM works w WHERE w.id IN (SELECT value FROM json_each(?))"
    )))
    .bind(&ids)
    .fetch_all(db.pool())
    .await?;
    let authors = authors_of(db, &ids).await?;
    let holdings = Holdings::load(db, &ids).await?;
    let audiences = Audiences::load(db).await?;
    let books: HashMap<i64, BookKey> = rows
        .iter()
        .map(|row| {
            let authors = authors.get(&row.id).map_or(&[][..], Vec::as_slice);
            let key = row.key(authors).in_formats(holdings.kinds(row.id));
            (row.id, key)
        })
        .collect();
    let mut conn = db.pool().acquire().await?;
    for &(a, b) in pairs {
        let same = books
            .get(&a)
            .zip(books.get(&b))
            .is_some_and(|(x, y)| x.same_book(y))
            && audiences.all_same(holdings.libraries(a), holdings.libraries(b));
        if same && !kept_apart(&mut conn, a, b).await? {
            joined.insert((a, b));
        }
    }
    Ok(joined)
}

/// The groups of works that match each other by title and author.
async fn groups(db: &Db) -> Result<(Vec<Vec<i64>>, BTreeSet<(i64, i64)>)> {
    let rows: Vec<Row> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {ROW_COLUMNS} FROM works w WHERE {LINKABLE} ORDER BY w.id"
    )))
    .fetch_all(db.pool())
    .await?;
    let keys: Vec<(i64, String)> =
        sqlx::query_as("SELECT id, title_key FROM works WHERE title_key IS NOT NULL")
            .fetch_all(db.pool())
            .await?;
    let mut indexed: HashMap<String, Vec<i64>> = HashMap::new();
    for (id, key) in keys {
        indexed.entry(key).or_default().push(id);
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
    let candidates: BTreeSet<i64> = pairs.iter().flat_map(|&(a, b)| [a, b]).collect();
    let ids = json_ids(candidates.iter().copied());
    let authors = authors_of(db, &ids).await?;
    let holdings = Holdings::load(db, &ids).await?;
    let audiences = Audiences::load(db).await?;
    // Folded once per work, however many it is compared with.
    let books: HashMap<i64, BookKey> = candidates
        .iter()
        .map(|&id| {
            let authors = authors.get(&id).map_or(&[][..], Vec::as_slice);
            (id, by_id[&id].key(authors).in_formats(holdings.kinds(id)))
        })
        .collect();

    // The matching pairs, and the connected groups they form.
    fn root(parent: &BTreeMap<i64, i64>, mut id: i64) -> i64 {
        while let Some(&up) = parent.get(&id) {
            id = up;
        }
        id
    }
    let mut matching = BTreeSet::new();
    let mut parent: BTreeMap<i64, i64> = BTreeMap::new();
    let mut linked = BTreeSet::new();
    for (a, b) in pairs {
        if books[&a].same_book(&books[&b])
            && audiences.all_same(holdings.libraries(a), holdings.libraries(b))
        {
            matching.insert((a, b));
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

/// The works of a group, the one to keep first; `None` if the group is to stay as it is.
async fn ranked(
    db: &Db,
    group: &[i64],
    matching: &BTreeSet<(i64, i64)>,
) -> Result<Option<Vec<i64>>> {
    let mut conn = db.pool().acquire().await?;
    for (i, &a) in group.iter().enumerate() {
        for &b in &group[i + 1..] {
            if !matching.contains(&(a.min(b), a.max(b))) || kept_apart(&mut conn, a, b).await? {
                return Ok(None);
            }
        }
    }
    drop(conn);
    let mut weighed = Vec::with_capacity(group.len());
    for &id in group {
        weighed.push((weight(db, id).await?, id));
    }
    // Best first; of equals, the oldest.
    weighed.sort_by_key(|(w, id)| {
        (
            std::cmp::Reverse((w.edited, w.main, w.other, accents(&w.title))),
            *id,
        )
    });
    Ok(Some(weighed.into_iter().map(|(_, id)| id).collect()))
}

/// Merge the works that are one book by title and author. Safe to repeat: what is left after
/// one pass is left alone by the next, unless something changed. `config_dir` holds the cover
/// files; the surviving work gets a cover if any of them had one.
///
/// The work with more metadata (cover, provider match, description, then the rest) survives,
/// one edited by hand before all others; it is given what it lacks ([`absorb`]), and every
/// user's reviews, reads and folders move as in a merge by hand ([`edit::merge_works`]), except
/// that a review is never thrown away: such works stay apart.
///
/// A merge that fails is logged and counted as kept apart; the rest of the pass goes on. The
/// caller sees to it that no scan runs meanwhile.
pub async fn link_duplicates(db: &Db, config_dir: &Path, now: i64) -> Result<LinkReport> {
    let _one_at_a_time = PASS.lock().await;
    let mut report = LinkReport::default();
    let (groups, matching) = groups(db).await?;
    for group in groups {
        let order = match ranked(db, &group, &matching).await {
            Ok(Some(order)) => order,
            Ok(None) => {
                report.kept_apart += 1;
                continue;
            }
            Err(e) => {
                tracing::warn!(works = ?group, error = %e, "cannot merge these works");
                report.kept_apart += 1;
                continue;
            }
        };
        let into = order[0];
        let mut left = false;
        for &from in &order[1..] {
            match merge_pair(db, config_dir, into, from, now).await {
                Ok(Merge::Done) => report.merged += 1,
                Ok(Merge::Gone) => {}
                Ok(Merge::KeptApart) => left = true,
                Err(e) => {
                    tracing::warn!(into, from, error = %e, "cannot merge two works");
                    left = true;
                }
            }
        }
        report.kept_apart += u64::from(left);
    }
    Ok(report)
}

/// How [`merge_pair`] went.
enum Merge {
    Done,
    /// Something changed since the pass looked: merging would now lose something.
    KeptApart,
    /// One of the two works is gone.
    Gone,
}

/// Merge work `from` into `into`, all in one transaction, after checking inside it that nothing
/// of anybody's gets lost.
async fn merge_pair(db: &Db, config_dir: &Path, into: i64, from: i64, now: i64) -> Result<Merge> {
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    let there: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM works WHERE id IN (?, ?)")
        .bind(into)
        .bind(from)
        .fetch_one(&mut *tx)
        .await?;
    if there != 2 {
        return Ok(Merge::Gone);
    }
    if kept_apart(&mut tx, into, from).await? {
        return Ok(Merge::KeptApart);
    }
    share_review_text(&mut tx, from, into, now).await?;
    share_review_text(&mut tx, into, from, now).await?;
    covers::copy_cover_tx(&mut tx, config_dir, from, into).await?;
    let donor: Work = sqlx::query_as("SELECT * FROM works WHERE id = ?")
        .bind(from)
        .fetch_one(&mut *tx)
        .await?;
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
    // The two are visible to the same users: everything may move.
    absorb_tx(&mut tx, into, &donor, true, now).await?;
    carry_edited_lists(&mut tx, from, into).await?;
    edit::merge_works_tx(&mut tx, into, &[from], now).await?;
    tx.commit().await?;
    remove_merged_covers(db, config_dir, from).await?;
    Ok(Merge::Done)
}

/// Genres and tags a person set on the donor move with their lock, unless the other work has its
/// own locked (ADR 0026).
async fn carry_edited_lists(tx: &mut Transaction<'_, Sqlite>, from: i64, into: i64) -> Result<()> {
    for (field, statement) in [
        (
            "genres",
            "UPDATE works SET genres = (SELECT genres FROM works WHERE id = ?1),
                 locked_fields = json_insert(locked_fields, '$[#]', 'genres') WHERE id = ?2
             AND EXISTS (SELECT 1 FROM works d, json_each(d.locked_fields) l
                         WHERE d.id = ?1 AND l.value = ?3)
             AND NOT EXISTS (SELECT 1 FROM json_each(works.locked_fields) WHERE value = ?3)",
        ),
        (
            "tags",
            "UPDATE works SET tags = (SELECT tags FROM works WHERE id = ?1),
                 locked_fields = json_insert(locked_fields, '$[#]', 'tags') WHERE id = ?2
             AND EXISTS (SELECT 1 FROM works d, json_each(d.locked_fields) l
                         WHERE d.id = ?1 AND l.value = ?3)
             AND NOT EXISTS (SELECT 1 FROM json_each(works.locked_fields) WHERE value = ?3)",
        ),
    ] {
        sqlx::query(statement)
            .bind(from)
            .bind(into)
            .bind(field)
            .execute(&mut **tx)
            .await?;
    }
    Ok(())
}

/// Delete the cover files of the merged work `id`. Ids can be given out again, so this holds the
/// write lock, under which no new work can appear, and leaves the files of a work that has.
async fn remove_merged_covers(db: &Db, config_dir: &Path, id: i64) -> Result<()> {
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    let reused: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM works WHERE id = ?)")
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
    if !reused {
        covers::remove_cover_files(config_dir, id).await;
    }
    tx.commit().await?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reviews::{self, NewReview};

    async fn work(db: &Db, title: &str) -> i64 {
        let new = NewWork {
            title: title.into(),
            ..NewWork::default()
        };
        crate::works::insert(db, &new).await.unwrap()
    }

    async fn cover(db: &Db, config: &Path, work: i64) {
        covers::store_cover(db, config, work, b"image", "image/png", "embedded", None)
            .await
            .unwrap();
    }

    /// What the pass saw may have changed by the time it merges: the check inside the merge's
    /// own transaction is the one that counts, and a refused merge leaves nothing behind.
    #[tokio::test]
    async fn a_merge_checks_again_inside_its_transaction() {
        let db = Db::open_in_memory().await.unwrap();
        let config = tempfile::tempdir().unwrap();
        let (into, from) = (work(&db, "A").await, work(&db, "A").await);
        cover(&db, config.path(), from).await;
        let user = crate::users::create(&db, "u", "h", crate::UserRole::User)
            .await
            .unwrap()
            .id;
        for (id, stars) in [(into, 2), (from, 10)] {
            let review = NewReview {
                rating_half_stars: Some(stars),
                body: String::new(),
            };
            reviews::upsert(&db, user, id, &review, 1).await.unwrap();
        }
        let done = merge_pair(&db, config.path(), into, from, 2).await.unwrap();
        assert!(matches!(done, Merge::KeptApart));
        assert!(covers::get(&db, into).await.unwrap().is_none());
        assert!(crate::works::exists(&db, from).await.unwrap());

        let done = merge_pair(&db, config.path(), into, from + 100, 2)
            .await
            .unwrap();
        assert!(matches!(done, Merge::Gone));
    }

    /// Ids are given out again: the files of a work that has the id of a merged one stay.
    #[tokio::test]
    async fn the_cover_files_of_a_reused_id_are_left_alone() {
        let db = Db::open_in_memory().await.unwrap();
        let config = tempfile::tempdir().unwrap();
        let id = work(&db, "Merged away").await;
        assert!(crate::works::delete(&db, id).await.unwrap());
        let reused = work(&db, "Newcomer").await;
        assert_eq!(reused, id, "SQLite gives the highest id out again");
        cover(&db, config.path(), reused).await;
        let file = config.path().join(format!("covers/{id}.png"));

        remove_merged_covers(&db, config.path(), id).await.unwrap();
        assert!(file.is_file(), "the newcomer's cover");

        assert!(crate::works::delete(&db, reused).await.unwrap());
        remove_merged_covers(&db, config.path(), id).await.unwrap();
        assert!(!file.exists());
    }
}
